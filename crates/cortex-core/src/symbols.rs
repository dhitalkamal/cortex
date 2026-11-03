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

    let namespaces = if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        crate::ts_ns::namespace_imports(tree.root_node(), rope)
    } else {
        Default::default()
    };
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        for cap in m.captures {
            // a rust pattern root expands to the local names it binds
            let expanded =
                crate::rust_locals::expand(lang, names[cap.index as usize], cap.node, rope);
            let expanded = expanded
                .into_iter()
                .flat_map(|(n, c)| crate::python_locals::expand(lang, c, n));
            for (node, capture) in expanded {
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
                let ns_capture = matches!(capture, "ref.nsmember" | "ref.nstype");
                let js_like = matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript);
                // `export { a } from "m"` uses `a` of module m
                let mut ns_module = if capture == "ref" && js_like {
                    crate::ts_ns::reexport_source(node, rope)
                } else {
                    None
                };
                if capture.starts_with("ref")
                    && !ns_capture
                    && ns_module.is_none()
                    && js_like
                    && is_declaration_name(node, rope)
                {
                    continue;
                }
                // `ns.member` of a namespace import: kept only when the
                // qualifier really is one, and tagged with its module
                if ns_capture {
                    ns_module = crate::ts_ns::member_module(node, rope, &namespaces);
                    if ns_module.is_none() {
                        continue;
                    }
                }
                if matches!(lang, Lang::TypeScript | Lang::Tsx)
                    && node.kind() == "identifier"
                    && in_type_params_error(node)
                    && is_variance_word(node, rope)
                {
                    continue;
                }
                if matches!(lang, Lang::TypeScript | Lang::Tsx)
                    && capture == "def.binding"
                    && node.parent().is_some_and(|p| p.is_error())
                    && !in_type_params_error(node)
                {
                    continue;
                }
                // a method in an object literal is a property of that value,
                // not a definition other code can name
                if capture == "def.method"
                    && node
                        .parent()
                        .and_then(|m| m.parent())
                        .is_some_and(|o| o.kind() == "object")
                {
                    continue;
                }
                // go: the type after a package qualifier (`http.Client`) belongs to
                // the package, not to this file's scope, so it is never a bare type
                if lang == Lang::Go && capture == "ref.type" && is_qualified_type_name(node) {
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
                let mut kind = if capture == "ref.nstype" {
                    SymbolKind::TypeRef
                } else {
                    SymbolKind::from_capture(capture)
                };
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
                let scope = if kind == SymbolKind::Binding {
                    local_binding_scope(node, lang)
                } else if role == SymbolRole::Def {
                    enclosing_scope(node, lang)
                } else {
                    None
                };
                let module = if ns_module.is_some() {
                    ns_module
                } else if capture == "def.module" {
                    crate::rust_paths::mod_path_attr(node, rope)
                } else if capture == "import.glob" {
                    crate::rust_paths::glob_path(node, rope)
                } else if role == SymbolRole::Import {
                    import_module(node, rope)
                } else if lang == Lang::Rust {
                    crate::rust_paths::qualifier(node, rope)
                } else {
                    None
                };
                let mut name = rope.byte_slice(range.clone()).to_string();
                // rust `use super::*` is recorded as an import named `*`
                if capture == "import.glob" {
                    name = "*".to_string();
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
                } else {
                    role != SymbolRole::Def || is_exported(node, lang, &name)
                };
                // a python import with a redundant alias or a noqa is an explicit re-export
                let attributed = match role {
                    SymbolRole::Def => is_attributed(node, lang, rope),
                    SymbolRole::Import => {
                        lang == Lang::Python
                            && (crate::python_refs::is_redundant_alias(node, rope)
                                || crate::python_refs::has_noqa(node, rope))
                    }
                    SymbolRole::Ref => false,
                };
                let quiet = role == SymbolRole::Ref
                    && match lang {
                        Lang::Rust => capture == "ref.use" || crate::rust_paths::is_path_head(node),
                        Lang::Python => capture == "ref.use",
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
    if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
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

/// an identifier inside an error node that sits in a type parameter list
fn in_type_params_error(node: Node) -> bool {
    node.parent().is_some_and(|p| {
        p.is_error()
            && p.parent()
                .is_some_and(|g| matches!(g.kind(), "type_parameters" | "type_parameter"))
    })
}

/// `in`, `out` or `const`: a variance modifier the typescript grammar could
/// not parse, not a name.
fn is_variance_word(node: Node, rope: &Rope) -> bool {
    matches!(
        rope.byte_slice(node.byte_range()).to_string().as_str(),
        "in" | "out" | "const"
    )
}
