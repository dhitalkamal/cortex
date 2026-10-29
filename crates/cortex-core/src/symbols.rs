use std::collections::HashSet;

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Query, QueryCursor, TextProvider, Tree};

use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// Feeds node text to Tree-sitter's query engine directly from the rope, so a
/// query needs no `String` snapshot of the buffer.
pub(crate) struct RopeText<'a> {
    pub(crate) rope: &'a Rope,
}

pub(crate) struct ByteChunks<'a> {
    inner: ropey::iter::Chunks<'a>,
}

impl<'a> Iterator for ByteChunks<'a> {
    type Item = &'a [u8];
    fn next(&mut self) -> Option<&'a [u8]> {
        self.inner.next().map(str::as_bytes)
    }
}

impl<'a> TextProvider<&'a [u8]> for RopeText<'a> {
    type I = ByteChunks<'a>;
    fn text(&mut self, node: Node) -> Self::I {
        ByteChunks {
            inner: self.rope.byte_slice(node.byte_range()).chunks(),
        }
    }
}

/// The module path a Rust import comes through: for `use a::helper`, `a`; for
/// `use crate::foo::helper`, `crate::foo`. The full prefix (not just the last
/// segment) so path-aware resolution can place it in the module tree.
fn import_module(node: Node, rope: &Rope) -> Option<String> {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    // rust: `use a::name;` -> path is the scoped_identifier's `path`;
    // `use a::{name, ...};` -> path is the enclosing scoped_use_list's `path`.
    if let Some(parent) = node.parent() {
        match parent.kind() {
            "scoped_identifier" => return parent.child_by_field_name("path").map(text),
            "use_list" => {
                return parent
                    .parent()
                    .filter(|g| g.kind() == "scoped_use_list")
                    .and_then(|g| g.child_by_field_name("path"))
                    .map(text);
            }
            _ => {}
        }
    }
    // python / typescript: the module is named by the enclosing import statement.
    // python `from foo.bar import x` / `from .foo import x` -> the `module_name`
    // node's text (dots included); ts `import {x} from './foo'` -> the source
    // string's fragment (quotes stripped).
    let mut current = node.parent();
    while let Some(p) = current {
        match p.kind() {
            "import_from_statement" => return p.child_by_field_name("module_name").map(text),
            "import_statement" => {
                let src = p.child_by_field_name("source")?;
                let frag = src.named_child(0).unwrap_or(src);
                return Some(text(frag));
            }
            _ => current = p.parent(),
        }
    }
    None
}

/// go: true when `node` is the `name` of a `pkg.Name` qualified type.
fn is_qualified_type_name(node: Node) -> bool {
    node.parent().is_some_and(|p| {
        p.kind() == "qualified_type"
            && p.child_by_field_name("name")
                .is_some_and(|n| n.id() == node.id())
    })
}

/// go: the package name an unaliased import binds, the last path segment of
/// the quoted path (`"net/http"` -> `http`).
fn go_import_name(literal: &str) -> String {
    let path = literal.trim_matches(|c| c == '"' || c == '`');
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// The type a definition is a member of: the enclosing `impl` type (Rust) or
/// class (Python/TypeScript/JavaScript). `None` for free functions.
fn container_of(node: Node, rope: &Rope) -> Option<String> {
    let mut current = node.parent();
    while let Some(parent) = current {
        match parent.kind() {
            "impl_item" => {
                let ty = parent.child_by_field_name("type")?;
                let text = rope.byte_slice(ty.byte_range()).to_string();
                return Some(text.rsplit("::").next().unwrap_or(&text).to_string());
            }
            "class_definition" | "class_declaration" => {
                let name = parent.child_by_field_name("name")?;
                return Some(rope.byte_slice(name.byte_range()).to_string());
            }
            // go: a method_declaration binds its type through a receiver
            // (`func (c Config) m()` / `func (c *Config) m()`). only go has this
            // field; java's method_declaration has none, so it keeps walking to
            // its enclosing class above.
            "method_declaration" => {
                if let Some(recv) = parent.child_by_field_name("receiver") {
                    if let Some(ty) = go_receiver_type(recv, rope) {
                        return Some(ty);
                    }
                }
                current = parent.parent();
            }
            _ => current = parent.parent(),
        }
    }
    None
}

/// The type name of a Go method receiver, stripping a leading pointer:
/// `(c Config)` and `(c *Config)` both yield `Config`.
fn go_receiver_type(receiver: Node, rope: &Rope) -> Option<String> {
    let param = receiver.named_child(0)?; // parameter_declaration
    let ty = param.child_by_field_name("type")?;
    type_name(ty, rope)
}

/// The bare type name of a type node, unwrapping a Go `pointer_type` (`*Config`).
fn type_name(node: Node, rope: &Rope) -> Option<String> {
    match node.kind() {
        "type_identifier" => Some(rope.byte_slice(node.byte_range()).to_string()),
        "pointer_type" => node.named_child(0).and_then(|c| type_name(c, rope)),
        _ => None,
    }
}

/// Whether a definition (`node` is its name) is visible outside its module/file.
/// Conservative: returns true whenever visibility can't be determined, so a
/// public definition is never mistaken for private.
fn is_exported(node: Node, lang: Lang, name: &str) -> bool {
    match lang {
        // rust: a module-level item is public only with a `pub` visibility_modifier.
        Lang::Rust => enclosing_has_child(node, "visibility_modifier"),
        // go: exported iff the name begins with an uppercase letter.
        Lang::Go => name.chars().next().is_some_and(char::is_uppercase),
        // ts/js: exported iff the declaration sits under an `export_statement`.
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => under_kind(node, "export_statement"),
        // java: exported unless an explicit `private` modifier (package-private,
        // protected, and public are all reachable elsewhere, so not flagged).
        Lang::Java => !java_is_private(node),
        // python: private only by the single-underscore convention; dunders
        // (`__init__`) are implicitly-called, so treated as exported.
        Lang::Python => !(name.starts_with('_') && !name.starts_with("__")),
        // languages without a visibility notion: treat everything as exported.
        _ => true,
    }
}

/// Whether the def's item (its parent, or grandparent) has a direct child of
/// the given kind - used for Rust's `visibility_modifier`.
fn enclosing_has_child(node: Node, kind: &str) -> bool {
    let mut cur = node.parent();
    for _ in 0..2 {
        let Some(p) = cur else { return false };
        if child_of_kind(p, kind).is_some() {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// Whether any close ancestor of `node` has the given kind - used for a TS/JS
/// `export_statement` wrapping a declaration.
fn under_kind(node: Node, kind: &str) -> bool {
    let mut cur = node.parent();
    for _ in 0..4 {
        let Some(p) = cur else { return false };
        if p.kind() == kind {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// Whether a Java member declaration carries a `private` modifier.
fn java_is_private(node: Node) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if matches!(
            p.kind(),
            "method_declaration"
                | "field_declaration"
                | "class_declaration"
                | "interface_declaration"
                | "constructor_declaration"
        ) {
            return child_of_kind(p, "modifiers")
                .is_some_and(|m| child_of_kind(m, "private").is_some());
        }
        cur = p.parent();
    }
    false
}

/// Whether a definition (`node` is its name) carries an attribute. Rust
/// attributes are `attribute_item` nodes preceding the item as siblings, so we
/// check the item's previous sibling. Other languages: not modeled (false).
fn is_attributed(node: Node, lang: Lang) -> bool {
    if lang != Lang::Rust {
        return false;
    }
    // the item is the name's parent (function_item, struct_item, ...).
    node.parent()
        .and_then(|item| item.prev_sibling())
        .is_some_and(|s| s.kind() == "attribute_item")
}

/// The first child of `node` (named or anonymous) with the given kind.
fn child_of_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    (0..node.child_count())
        .filter_map(|i| node.child(i))
        .find(|c| c.kind() == kind)
}

/// The nearest enclosing block a node sits inside — a definition's lexical
/// scope. `None` at module level. Works across languages because Rust/Python
/// use `block` and TypeScript uses `statement_block` for function bodies.
fn enclosing_scope(node: Node) -> Option<(usize, usize)> {
    let mut current = node.parent();
    while let Some(parent) = current {
        match parent.kind() {
            "block" | "statement_block" => {
                return Some((parent.start_byte(), parent.end_byte()));
            }
            _ => current = parent.parent(),
        }
    }
    None
}

/// The scope of a Python local binding (`@def.binding`): the whole enclosing
/// lambda, function or comprehension node. Parameters live outside a function's body block and
/// a lambda has no block, so `enclosing_scope` would miss both.
fn local_binding_scope(node: Node, lang: Lang) -> Option<(usize, usize)> {
    let mut current = node.parent();
    let mut root = node;
    while let Some(parent) = current {
        if matches!(
            parent.kind(),
            "lambda"
                | "function_definition"
                | "function_declaration"
                | "method_declaration"
                | "func_literal"
                | "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression"
        ) || (lang == Lang::Go && is_go_local_scope(parent.kind()))
        {
            return Some((parent.start_byte(), parent.end_byte()));
        }
        root = parent;
        current = parent.parent();
    }
    // go package level (var/const outside any function): no scope, so the name
    // is visible to every file of the package
    if lang == Lang::Go {
        return None;
    }
    // module level (a `with ... as name`): scope to the whole file, so the name
    // resolves anywhere in it but, being scoped, never leaks to importing files
    Some((root.start_byte(), root.end_byte()))
}

/// Go nodes that bound a local: a block, a statement whose init clause or
/// alias declares names (if, for, switch), or a case clause body.
fn is_go_local_scope(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "if_statement"
            | "for_statement"
            | "expression_switch_statement"
            | "type_switch_statement"
            | "expression_case"
            | "type_case"
            | "default_case"
            | "communication_case"
            | "select_statement"
    )
}

/// A local variable/parameter and its inferred type, visible within a byte
/// range: `(name, type, scope_lo, scope_hi)`.
pub type Binding = (String, String, usize, usize);

/// The visibility range of a binding: its nearest enclosing block, or — for a
/// parameter, which lives outside the body block — the enclosing function.
pub(crate) fn binding_scope(node: Node) -> Option<(usize, usize)> {
    let mut current = node.parent();
    while let Some(parent) = current {
        match parent.kind() {
            "block"
            | "statement_block"
            | "function_item"
            | "function_definition"
            | "function_declaration"
            | "method_declaration"
            | "method_definition" => {
                return Some((parent.start_byte(), parent.end_byte()));
            }
            _ => current = parent.parent(),
        }
    }
    None
}

/// Pair each `@name` capture with its `@type` within a match, scoping the
/// binding to the name's enclosing block.
pub fn extract_bindings(query: &Query, tree: &Tree, rope: &Rope) -> Vec<Binding> {
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut out = Vec::new();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        let mut name_node = None;
        let mut type_node = None;
        for cap in m.captures {
            match names[cap.index as usize] {
                "name" => name_node = Some(cap.node),
                "type" => type_node = Some(cap.node),
                _ => {}
            }
        }
        if let (Some(nn), Some(tn)) = (name_node, type_node) {
            if let Some((lo, hi)) = binding_scope(nn) {
                let name = rope.byte_slice(nn.byte_range()).to_string();
                let ty = rope.byte_slice(tn.byte_range()).to_string();
                // `var` (java/ts) and `auto` (c++) are inference placeholders, not
                // real types; skip them so value-based inference drives instead.
                if ty == "var" || ty == "auto" {
                    continue;
                }
                out.push((name, ty, lo, hi));
            }
        }
    }
    out
}

/// A function/method's declared return type: `(container, name, return_type)`,
/// where `container` is the enclosing `impl`/class type (`None` for free
/// functions). Container-keyed so `Config::build -> Widget` and `Other::build ->
/// Thing` don't collide during method-chain inference.
pub type TypedReturn = (Option<String>, String, String);

/// Extract each function/method's return type with its container (`@fname` ->
/// `@ret`, container from the enclosing `impl`/class).
pub fn extract_typed_returns(query: &Query, tree: &Tree, rope: &Rope) -> Vec<TypedReturn> {
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut out = Vec::new();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        let mut fname = None;
        let mut ret = None;
        for cap in m.captures {
            match names[cap.index as usize] {
                "fname" => fname = Some(cap.node),
                "ret" => ret = Some(cap.node),
                _ => {}
            }
        }
        if let (Some(fnn), Some(rn)) = (fname, ret) {
            out.push((
                container_of(fnn, rope),
                rope.byte_slice(fnn.byte_range()).to_string(),
                rope.byte_slice(rn.byte_range()).to_string(),
            ));
        }
    }
    out
}

/// Run a language's tags query over a whole tree.
pub fn extract(query: &Query, tree: &Tree, rope: &Rope, file: FileId, lang: Lang) -> Vec<Symbol> {
    extract_range(query, tree, rope, file, 0, usize::MAX, lang)
}

/// Run the tags query over just `[lo, hi)` — the primitive that makes
/// re-indexing O(edit) instead of O(file). Capture names starting with `def`
/// are definitions; everything else is a reference.
#[allow(clippy::too_many_arguments)]
pub fn extract_range(
    query: &Query,
    tree: &Tree,
    rope: &Rope,
    file: FileId,
    lo: usize,
    hi: usize,
    lang: Lang,
) -> Vec<Symbol> {
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(lo..hi);
    let mut out = Vec::new();

    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        for cap in m.captures {
            let capture = names[cap.index as usize];
            // go: the type after a package qualifier (`http.Client`) belongs to
            // the package, not to this file's scope, so it is never a bare type
            if lang == Lang::Go && capture == "ref.type" && is_qualified_type_name(cap.node) {
                continue;
            }
            let mut kind = SymbolKind::from_capture(capture);
            let role = if capture.starts_with("def") {
                SymbolRole::Def
            } else if capture == "import" {
                SymbolRole::Import
            } else {
                SymbolRole::Ref
            };
            let container = if role == SymbolRole::Def && kind != SymbolKind::Binding {
                container_of(cap.node, rope)
            } else {
                None
            };
            // A function defined inside a type/class is a method.
            if container.is_some() && kind == SymbolKind::Function {
                kind = SymbolKind::Method;
            }
            let range = cap.node.byte_range();
            let scope = if kind == SymbolKind::Binding {
                local_binding_scope(cap.node, lang)
            } else if role == SymbolRole::Def {
                enclosing_scope(cap.node)
            } else {
                None
            };
            let module = if role == SymbolRole::Import {
                import_module(cap.node, rope)
            } else {
                None
            };
            let mut name = rope.byte_slice(range.clone()).to_string();
            // go: an unaliased import binds the last segment of its path string
            if lang == Lang::Go
                && role == SymbolRole::Import
                && cap.node.kind() != "package_identifier"
            {
                name = go_import_name(&name);
            }
            // visibility and attributes are meaningful only for definitions.
            let exported = role != SymbolRole::Def || is_exported(cap.node, lang, &name);
            let attributed = role == SymbolRole::Def && is_attributed(cap.node, lang);
            out.push(Symbol {
                name,
                role,
                file,
                start_byte: range.start,
                end_byte: range.end,
                scope,
                kind,
                module,
                container,
                exported,
                attributed,
            });
        }
    }

    // A type name at its own definition site is captured both as a def and as a
    // type reference; drop the self-referential duplicate.
    let def_ranges: HashSet<(usize, usize)> = out
        .iter()
        .filter(|s| s.role == SymbolRole::Def)
        .map(|s| (s.start_byte, s.end_byte))
        .collect();
    out.retain(|s| s.role == SymbolRole::Def || !def_ranges.contains(&(s.start_byte, s.end_byte)));
    out
}
