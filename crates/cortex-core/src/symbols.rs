use std::collections::HashSet;

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, QueryCursor, TextProvider, Tree};

use crate::lang::Lang;
pub(crate) use crate::scope::binding_scope;
use crate::scope::{enclosing_scope, local_binding_scope};
use crate::symbol_imports::{import_module, use_chain, use_scope};
pub use crate::symbol_infer::{extract_bindings, extract_typed_returns, Binding, TypedReturn};
use crate::symbol_lang::{go_import_name, is_qualified_type_name, ruby_call_is_open};
use crate::symbol_meta::{container_of, is_attributed, is_exported};
pub use crate::tags_query::TagsQuery;
use crate::ts_refs::dedupe_refs;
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

pub fn extract(
    query: &TagsQuery,
    tree: &Tree,
    rope: &Rope,
    file: FileId,
    lang: Lang,
) -> Vec<Symbol> {
    extract_range(query, tree, rope, file, 0, usize::MAX, lang)
}

/// Run the tags query over just `[lo, hi)` — the primitive that makes
/// re-indexing O(edit) instead of O(file). Capture names starting with `def`
/// are definitions; everything else is a reference.
#[allow(clippy::too_many_arguments)]
pub fn extract_range(
    query: &TagsQuery,
    tree: &Tree,
    rope: &Rope,
    file: FileId,
    lo: usize,
    hi: usize,
    lang: Lang,
) -> Vec<Symbol> {
    // js/ts only: one copy of the source serves the `declare` and the
    // dynamic-import prefilters
    let js_text =
        matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript).then(|| rope.to_string());
    let passes = query.for_source(
        js_text.as_deref().unwrap_or(""),
        tree.root_node().has_error(),
    );
    let dynamic = passes.len() > 1;
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(lo..hi);
    let mut out = Vec::new();
    let mod_bodies = if lang == Lang::Rust {
        crate::symbol_meta::inline_mod_bodies(tree.root_node(), lo, hi)
    } else {
        vec![]
    };

    let walker = crate::walk::Walker::new(tree.root_node());
    // only a file that says `declare` can hold an ambient declaration
    let may_declare = js_text.as_deref().is_some_and(|t| t.contains("declare"));
    let mut members = crate::member_refs::Collector::default();
    let mut fixture_uses = Vec::new();
    let namespaces = crate::ts_ns::namespace_imports(lang, tree.root_node(), rope, dynamic);
    for query in passes {
        let names = query.capture_names();
        let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
        while let Some(m) = it.next() {
            members.on_match(names, m.captures, &walker);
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
                    if lang == Lang::Python && capture == "fixture.params" {
                        fixture_uses.extend(crate::python_refs::fixture_uses(node, rope, file));
                        continue;
                    }
                    // `.macro` marks a name found inside a macro call's tokens
                    let (capture, in_macro) = match capture.strip_suffix(".macro") {
                        Some(c) => (c, true),
                        None => (capture, false),
                    };
                    if lang == Lang::Python && capture.starts_with("ref.string") {
                        if capture == "ref.string"
                            || crate::python_refs::in_annotation(node, rope, &walker)
                        {
                            out.extend(crate::python_refs::string_refs(node, rope, file));
                        }
                        continue;
                    }
                    if lang == Lang::Python
                        && capture == "ref.use"
                        && crate::python_refs::skip_use(node, &walker)
                    {
                        continue;
                    }
                    // js/ts: declaration names, variance words, namespace members
                    let ns_module = match crate::ts_ns::filter_capture(
                        lang,
                        capture,
                        node,
                        rope,
                        &namespaces,
                        &walker,
                    ) {
                        crate::ts_ns::Capture::Skip => continue,
                        crate::ts_ns::Capture::Keep(module) => module,
                    };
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
                    if lang == Lang::Rust
                        && capture == "ref.use"
                        && crate::rust_paths::skip_use(node)
                    {
                        continue;
                    }
                    if lang == Lang::Rust && capture == "ref" && crate::rust_paths::skip_ref(node) {
                        continue;
                    }
                    // a lifetime or loop label (`'run`) is its own namespace, never
                    // an item; the quote right before the name says so without a
                    // parent walk, which tree-sitter does from the root
                    let start = node.start_byte();
                    if lang == Lang::Rust && start > 0 && rope.byte(start - 1) == b'\'' {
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
                    // rust namespaces: a qualifier names a module or type, a
                    // callee a value (see `Index::resolve`). Both come from the
                    // `@ref` patterns; the catch-all `ref.use` copy of a name is
                    // dropped when a `ref` one exists, so it is left alone
                    if lang == Lang::Rust && kind == SymbolKind::Reference && capture == "ref" {
                        kind = crate::rust_paths::namespace_kind(node, &walker);
                    }
                    let role = if capture.starts_with("def") {
                        SymbolRole::Def
                    } else if capture.starts_with("import") {
                        SymbolRole::Import
                    } else {
                        SymbolRole::Ref
                    };
                    let container = if role == SymbolRole::Def && kind != SymbolKind::Binding {
                        container_of(node, rope, &walker)
                    } else {
                        None
                    };
                    // A function defined inside a type/class is a method.
                    if container.is_some() && kind == SymbolKind::Function {
                        kind = SymbolKind::Method;
                    }
                    // js/ts: a namespace member is not a method, but its
                    // container names the namespace for `N.member` lookups
                    let container = match container {
                        None if role == SymbolRole::Def
                            && kind != SymbolKind::Binding
                            && matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) =>
                        {
                            crate::symbol_meta::namespace_container(node, rope, &walker)
                        }
                        c => c,
                    };
                    let range = node.byte_range();
                    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
                    // a rust `use` item (and its groups) is walked once for both
                    // the module path and the block scope
                    let mut use_decl = None;
                    let module = if ns_module.is_some() {
                        ns_module
                    } else if lang == Lang::Python
                        && role == SymbolRole::Def
                        && kind != SymbolKind::Binding
                        && crate::python_refs::is_fixture(node, rope)
                    {
                        Some(crate::python_refs::FIXTURE.to_string())
                    } else if capture == "def.module" {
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
                        local_binding_scope(node, lang, &walker)
                    } else if role == SymbolRole::Def {
                        enclosing_scope(node, lang, &walker)
                    } else if lang == Lang::Rust && role == SymbolRole::Import {
                        // a rust `use` inside a block is block-scoped
                        use_scope(use_decl)
                    } else {
                        None
                    };
                    let mut name = rope.byte_slice(range.clone()).to_string();
                    // rust `use super::*` and js/ts `export * from "m"` are recorded
                    // as an import named `*`
                    if capture == "import.glob" || capture == "import.star" {
                        name = "*".to_string();
                    }
                    if capture == "import.dyn" {
                        name = crate::ts_dynamic::MARKER.to_string();
                    }
                    // `use a::b::{self}` imports module `b`: its name is the group
                    // path's last segment, not the keyword
                    let mut module = module;
                    if capture == "import.self" {
                        if let Some(full) = module.take() {
                            match full.rsplit_once("::") {
                                Some((head, last)) => {
                                    name = last.to_string();
                                    module = Some(head.to_string());
                                }
                                None => name = full,
                            }
                        }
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
                        role != SymbolRole::Def
                            || is_exported(node, lang, &name, may_declare, &walker)
                    };
                    // items a macro call emits are never proven unused or duplicate
                    // a python import with a redundant alias or a noqa is an explicit re-export
                    let trait_impl = role == SymbolRole::Def
                        && lang == Lang::Rust
                        && crate::symbol_meta::in_trait_impl(node, &walker);
                    let attributed = match role {
                        SymbolRole::Def => in_macro || is_attributed(node, lang, rope, &walker),
                        SymbolRole::Import => {
                            lang == Lang::Python
                                && (crate::python_refs::is_redundant_alias(node, rope)
                                    || crate::python_refs::has_noqa(node, rope))
                        }
                        // a rust ref in macro-name position (`json!`)
                        SymbolRole::Ref => capture == "ref.mname",
                        SymbolRole::MemberRef => false,
                    };
                    // a rust `use a::B as C` import is quiet too: the alias cannot
                    // be followed by name, so it binds locally (see index.rs)
                    let alias_import = role == SymbolRole::Import
                        && lang == Lang::Rust
                        && capture == "import.alias";
                    // js/ts: a default import (`import X from 'm'`) is quiet too:
                    // X is no name the module defines, so it follows the module's
                    // default export instead (see Index::resolve_imported)
                    let default_import = role == SymbolRole::Import
                        && lang != Lang::Rust
                        && node.parent().is_some_and(|p| p.kind() == "import_clause");
                    let quiet_import = alias_import || default_import;
                    let quiet = quiet_import
                        || role == SymbolRole::Ref
                            && match lang {
                                Lang::Rust => {
                                    capture == "ref.use"
                                        || capture == "ref.mname"
                                        || crate::rust_paths::is_path_head(node)
                                        || crate::rust_paths::is_inner_segment(node)
                                        || crate::rust_paths::is_group_head(node)
                                }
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
                        // a renamed dynamic binding keeps the exported name here
                        container: if capture == "import.dyn.bind" {
                            crate::ts_dynamic::imported_key(node, rope)
                        } else {
                            container
                        },
                        exported,
                        attributed,
                        quiet,
                        inline_mod: if lang == Lang::Python && role != SymbolRole::Ref {
                            crate::python_refs::conditional_block(node, &walker)
                        } else {
                            crate::symbol_meta::inline_mod_at(&mod_bodies, range.start)
                        },
                        trait_impl,
                    });
                }
            }
        }
    }

    // `receiver.name` member uses, resolved later by receiver type
    out.extend(members.finish(rope, file, lang, &walker));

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
    // a shorthand field pattern (`let Point { x, .. }`) is a field use and a
    // new local at the same bytes: both are real, so the use stays
    let shorthand = |s: &Symbol| {
        s.role == SymbolRole::MemberRef && crate::member_refs::is_shorthand(s.module.as_deref())
    };
    out.retain(|s| {
        s.role == SymbolRole::Def
            || shorthand(s)
            || !def_ranges.contains(&(s.start_byte, s.end_byte))
    });
    // rust: a plain identifier use already covered by a stronger ref (a call)
    // is the same occurrence, so keep only the stronger one
    let strong_refs: HashSet<(usize, usize)> = out
        .iter()
        .filter(|s| s.role == SymbolRole::Ref && !s.quiet)
        .map(|s| (s.start_byte, s.end_byte))
        .collect();
    // (a js/ts default import is quiet and shares its range with the plain
    // identifier ref, so imports are never dropped here)
    out.retain(|s| {
        !s.quiet
            || (s.role == SymbolRole::Import && lang != Lang::Rust)
            || !strong_refs.contains(&(s.start_byte, s.end_byte))
    });
    if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        dedupe_refs(&mut out);
    }
    // js/ts: a capitalized `const X = () => ..` matches both the function
    // and the component pattern, which is one def
    if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        let mut seen: HashSet<(usize, usize, SymbolKind)> = HashSet::new();
        out.retain(|s| {
            s.role != SymbolRole::Def || seen.insert((s.start_byte, s.end_byte, s.kind))
        });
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
    // js/ts: a top-level def named in a local export list is exported too
    if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        let named = crate::ts_default::local_export_names(tree, rope);
        if !named.is_empty() {
            for s in out.iter_mut() {
                if s.role == SymbolRole::Def && s.scope.is_none() && named.contains(&s.name) {
                    s.exported = true;
                }
            }
        }
    }
    // pytest fixture requests sit on the parameter's own name, so they join
    // after the dedupes above that would drop a use at a def's range
    out.extend(fixture_uses);
    out
}
