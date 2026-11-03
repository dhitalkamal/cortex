use std::collections::HashSet;

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Query, QueryCursor, TextProvider, Tree};

use crate::lang::Lang;
pub(crate) use crate::scope::binding_scope;
use crate::scope::{enclosing_scope, local_binding_scope};
use crate::symbol_meta::{container_of, is_attributed, is_exported};
use crate::ts_refs::{dedupe_refs, is_declaration_name};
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

/// The groups around an import in its `use` item and the item itself: for
/// `use a::{b::{c}}`, c sits in two scoped_use_lists, giving prefix `a::b`.
fn use_chain<'t>(
    node: Node<'t>,
    text: &dyn Fn(Node) -> String,
) -> (Option<String>, Option<Node<'t>>) {
    let mut parts = Vec::new();
    let mut cur = node;
    let mut decl = None;
    while let Some(parent) = cur.parent() {
        match parent.kind() {
            "scoped_use_list" => {
                if let Some(path) = parent.child_by_field_name("path") {
                    parts.push(text(path));
                }
            }
            "use_list" | "scoped_identifier" | "use_as_clause" | "use_wildcard" => {}
            "use_declaration" => {
                decl = Some(parent);
                break;
            }
            _ => break,
        }
        cur = parent;
    }
    parts.reverse();
    let prefix = (!parts.is_empty()).then(|| parts.join("::"));
    (prefix, decl)
}

/// `head` is a path written inside `node`'s use item; prepend any enclosing
/// group prefix so `use a::{b::c}` reports module `a::b`.
fn join_prefix(prefix: Option<String>, head: String) -> String {
    match prefix {
        Some(outer) => format!("{outer}::{head}"),
        None => head,
    }
}

/// The scope of a rust `use` written inside a block (a fn body); `None` for
/// module-level ones. A `use` at column 0 cannot be inside a block, which
/// skips the costly ancestor walk for most imports.
fn use_scope(decl: Option<Node>) -> Option<(usize, usize)> {
    decl.filter(|d| d.start_position().column > 0)
        .and_then(|d| crate::scope::enclosing_scope(d, Lang::Rust))
}

/// The module path a Rust import comes through: for `use a::helper`, `a`; for
/// `use crate::foo::helper`, `crate::foo`. The full prefix (not just the last
/// segment) so path-aware resolution can place it in the module tree.
fn import_module<'t>(node: Node<'t>, rope: &Rope) -> (Option<String>, Option<Node<'t>>) {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    // rust: `use a::name;` -> path is the scoped_identifier's `path`;
    // `use a::{name, ...};` -> path is the enclosing scoped_use_list's `path`.
    if let Some(parent) = node.parent() {
        let own = match parent.kind() {
            "scoped_identifier" => Some(parent.child_by_field_name("path").map(text)),
            // `use a::b as c;` and `use a::{b as c}`: the module is b's path
            "use_as_clause" => parent.child_by_field_name("path").map(|path| {
                if path.kind() == "scoped_identifier" {
                    path.child_by_field_name("path").map(text)
                } else {
                    None
                }
            }),
            "use_list" => Some(None),
            "use_declaration" => return (None, Some(parent)),
            _ => None,
        };
        if let Some(own) = own {
            let (prefix, decl) = use_chain(parent, &text);
            let module = match own {
                Some(head) => Some(join_prefix(prefix, head)),
                None => prefix,
            };
            return (module, decl);
        }
    }
    (import_module_other(node, rope), None)
}

/// The module a non-rust import comes through (see `import_module`).
fn import_module_other(node: Node, rope: &Rope) -> Option<String> {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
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

/// ruby: whether a call may reach a method outside the project: it has a
/// receiver (`OS.mac?`, type unknown) or sits in a subclass, where a bare call
/// can be a DSL method inherited from a framework base (`url "..."`).
fn ruby_call_is_open(node: Node) -> bool {
    let Some(call) = node.parent().filter(|p| p.kind() == "call") else {
        return false;
    };
    if call.child_by_field_name("receiver").is_some() {
        return true;
    }
    let mut cur = call.parent();
    while let Some(p) = cur {
        if p.kind() == "class" && p.child_by_field_name("superclass").is_some() {
            return true;
        }
        cur = p.parent();
    }
    false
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
    let mut segs = path.rsplit('/');
    let mut last = segs.next().unwrap_or(path);
    // a major-version directory (/v2) is not the package name
    if is_major_version(last) {
        last = segs.next().unwrap_or(last);
    }
    // gopkg.in style suffix: yaml.v3 -> yaml
    if let Some((base, ver)) = last.rsplit_once('.') {
        if is_major_version(ver) {
            last = base;
        }
    }
    // go-foo / foo-go name the package foo by convention
    let last = last.strip_prefix("go-").unwrap_or(last);
    let last = last.strip_suffix("-go").unwrap_or(last);
    last.to_string()
}

/// `v2`, `v10`: a go module major-version path element.
fn is_major_version(seg: &str) -> bool {
    seg.strip_prefix('v')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A local variable/parameter and its inferred type, visible within a byte
/// range: `(name, type, scope_lo, scope_hi)`.
pub type Binding = (String, String, usize, usize);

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
    let mod_bodies = if lang == Lang::Rust {
        crate::symbol_meta::inline_mod_bodies(tree.root_node(), lo, hi)
    } else {
        vec![]
    };

    let mut members = crate::member_refs::Collector::default();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        members.on_match(names, m.captures);
        for cap in m.captures {
            if crate::member_refs::Collector::owns(names[cap.index as usize]) {
                continue;
            }
            // a rust pattern root expands to the local names it binds
            let expanded =
                crate::rust_locals::expand(lang, names[cap.index as usize], cap.node, rope);
            let expanded = expanded
                .into_iter()
                .flat_map(|(n, c)| crate::python_locals::expand(lang, c, n));
            for (node, capture) in expanded {
                // `.macro` marks a name found inside a macro call's tokens
                let (capture, in_macro) = match capture.strip_suffix(".macro") {
                    Some(c) => (c, true),
                    None => (capture, false),
                };
                if lang == Lang::Python && capture.starts_with("ref.string") {
                    if capture == "ref.string" || crate::python_refs::in_annotation(node, rope) {
                        out.extend(crate::python_refs::string_refs(node, rope, file));
                    }
                    continue;
                }
                if lang == Lang::Python && capture == "ref.use" && crate::python_refs::skip_use(node)
                {
                    continue;
                }
                // typescript captures every identifier as a ref; skip the ones
                // that are declaration names
                if capture.starts_with("ref")
                    && matches!(lang, Lang::TypeScript | Lang::Tsx)
                    && is_declaration_name(node, rope)
                {
                    continue;
                }
                // go: the type after a package qualifier (`http.Client`) belongs to
                // the package, not to this file's scope, so it is never a bare type
                if lang == Lang::Go && capture == "ref.type" && is_qualified_type_name(node) {
                    continue;
                }
                // only a file-level macro call (column 0) is taken as item
                // position: it needs no ancestor walk, which is costly per call
                if capture == "import.marker" && node.start_position().column != 0 {
                    continue;
                }
                // a macro_rules! body is a template, not items
                if in_macro && crate::rust_paths::in_macro_definition(node) {
                    continue;
                }
                // go: the blank identifier is a write-only sink, never a reference
                if lang == Lang::Go
                    && capture == "ref"
                    && node.kind() == "identifier"
                    && rope.byte_slice(node.byte_range()) == "_"
                {
                    continue;
                }
                if lang == Lang::Rust && capture == "ref.use" && crate::rust_paths::skip_use(node) {
                    continue;
                }
                if lang == Lang::Rust && capture == "ref" && crate::rust_paths::skip_ref(node) {
                    continue;
                }
                if lang == Lang::Rust
                    && capture == "ref.type"
                    && crate::rust_paths::is_assoc_type_name(node)
                {
                    continue;
                }
                let mut kind = SymbolKind::from_capture(capture);
                let role = if capture.starts_with("def") {
                    SymbolRole::Def
                } else if capture.starts_with("import") {
                    SymbolRole::Import
                } else {
                    SymbolRole::Ref
                };
                let container = if role == SymbolRole::Def && kind != SymbolKind::Binding {
                    container_of(node, rope)
                } else {
                    None
                };
                // A function defined inside a type/class is a method.
                if container.is_some() && kind == SymbolKind::Function {
                    kind = SymbolKind::Method;
                }
                let range = node.byte_range();
                let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
                // a rust `use` item (and its groups) is walked once for both
                // the module path and the block scope
                let mut use_decl = None;
                let module = if capture == "def.module" {
                    crate::rust_paths::mod_path_attr(node, rope)
                } else if capture == "import.glob" {
                    let own = crate::rust_paths::glob_path(node, rope);
                    let (outer, decl) = use_chain(node, &text);
                    use_decl = decl;
                    match (outer, own) {
                        (Some(outer), Some(own)) => Some(format!("{outer}::{own}")),
                        (outer, own) => outer.or(own),
                    }
                } else if capture == "import.marker" {
                    None
                } else if role == SymbolRole::Import {
                    let (module, decl) = import_module(node, rope);
                    use_decl = decl;
                    module
                } else if lang == Lang::Rust {
                    crate::rust_paths::qualifier(node, rope)
                } else {
                    None
                };
                let scope = if kind == SymbolKind::Binding {
                    local_binding_scope(node, lang)
                } else if role == SymbolRole::Def {
                    enclosing_scope(node, lang)
                } else if lang == Lang::Rust && role == SymbolRole::Import {
                    // a rust `use` inside a block is block-scoped
                    use_scope(use_decl)
                } else {
                    None
                };
                let mut name = rope.byte_slice(range.clone()).to_string();
                // rust `use super::*` is recorded as an import named `*`
                if capture == "import.glob" {
                    name = "*".to_string();
                }
                // an item-level macro call may define items: a marker import
                // named `!` lets resolution give up on names it might make
                if capture == "import.marker" {
                    name = "!".to_string();
                }
                // go: an unaliased import binds the last segment of its path string
                if lang == Lang::Go
                    && role == SymbolRole::Import
                    && node.kind() != "package_identifier"
                {
                    name = go_import_name(&name);
                }
                // visibility and attributes are meaningful only for definitions.
                // a rust import is exported only as a `pub use` re-export
                let exported = if role == SymbolRole::Import && lang == Lang::Rust {
                    crate::rust_paths::is_reexport(node)
                } else if in_macro {
                    // an item a macro call emits: its visibility is unknown
                    true
                } else {
                    role != SymbolRole::Def || is_exported(node, lang, &name)
                };
                // items a macro call emits are never proven unused or duplicate
                // a python import with a redundant alias or a noqa is an explicit re-export
                let attributed = match role {
                    SymbolRole::Def => in_macro || is_attributed(node, lang, rope),
                    SymbolRole::Import => {
                        lang == Lang::Python
                            && (crate::python_refs::is_redundant_alias(node, rope)
                                || crate::python_refs::has_noqa(node, rope))
                    }
                    SymbolRole::Ref | SymbolRole::MemberRef => false,
                };
                let quiet = role == SymbolRole::Ref
                    && match lang {
                        Lang::Rust => capture == "ref.use" || crate::rust_paths::is_path_head(node),
                        Lang::Python => capture == "ref.use",
                        Lang::Ruby => ruby_call_is_open(node),
                        _ => false,
                    };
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
                    quiet,
                    inline_mod: if lang == Lang::Python && role != SymbolRole::Ref {
                        crate::python_refs::conditional_block(node)
                    } else {
                        crate::symbol_meta::inline_mod_at(&mod_bodies, range.start)
                    },
                });
            }
        }
    }

    // `receiver.name` member uses, resolved later by receiver type
    out.extend(members.finish(rope, file, lang));

    // rust: `{name}` captures in format strings are uses the grammar can't see
    if lang == Lang::Rust {
        out.extend(crate::rust_format::format_refs(tree, rope, file, lo, hi));
    }

    // A type name at its own definition site is captured both as a def and as a
    // type reference; drop the self-referential duplicate.
    let def_ranges: HashSet<(usize, usize)> = out
        .iter()
        .filter(|s| s.role == SymbolRole::Def)
        .map(|s| (s.start_byte, s.end_byte))
        .collect();
    out.retain(|s| s.role == SymbolRole::Def || !def_ranges.contains(&(s.start_byte, s.end_byte)));
    // rust: a plain identifier use already covered by a stronger ref (a call)
    // is the same occurrence, so keep only the stronger one
    let strong_refs: HashSet<(usize, usize)> = out
        .iter()
        .filter(|s| s.role == SymbolRole::Ref && !s.quiet)
        .map(|s| (s.start_byte, s.end_byte))
        .collect();
    out.retain(|s| !s.quiet || !strong_refs.contains(&(s.start_byte, s.end_byte)));
    if matches!(lang, Lang::TypeScript | Lang::Tsx) {
        dedupe_refs(&mut out);
    }
    // a declarator can be both a function/component def and a local binding;
    // keep the richer def so exports and kinds stay intact
    let named_defs: HashSet<(usize, usize)> = out
        .iter()
        .filter(|s| s.role == SymbolRole::Def && s.kind != SymbolKind::Binding)
        .map(|s| (s.start_byte, s.end_byte))
        .collect();
    out.retain(|s| {
        s.kind != SymbolKind::Binding || !named_defs.contains(&(s.start_byte, s.end_byte))
    });
    out
}
