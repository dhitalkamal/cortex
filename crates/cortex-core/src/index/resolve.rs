//! Resolving one reference: scoped defs, same-file items, rust qualified
//! paths, block imports and globs, then imports across files.

use super::{family, is_type_def, Index};
use crate::lang::Lang;
use crate::types::{Symbol, SymbolKind, SymbolRole};

impl<'g> Index<'g> {
    /// The definitions a reference resolves to. See `Graph::resolve` for the
    /// rules: innermost covering scoped def, then same-file module-level defs,
    /// then imported cross-file defs.
    pub fn resolve(&self, reference: &Symbol) -> Vec<&'g Symbol> {
        // member uses resolve through `member_targets`, never by bare name
        if reference.role == SymbolRole::MemberRef {
            return vec![];
        }
        let mut found = self.resolve_names(reference);
        if matches!(reference.kind, SymbolKind::PathRef | SymbolKind::CallRef) {
            found.retain(|d| d.kind.in_namespace_of(reference.kind));
        }
        if self.graph.lang_of(reference.file) == Some(Lang::Rust) {
            // a bare name (`call(..)`) never reaches an impl member. Only a
            // free candidate displaces them: a parser that left an impl open
            // to the end of the file (bat's build script) files later free
            // fns as members, and those must not go unresolved
            if reference.module.is_none()
                && found.iter().any(|d| !super::trait_assoc::is_impl_member(d))
            {
                found.retain(|d| !super::trait_assoc::is_impl_member(d));
            }
            found = super::inherent_first(found);
        }
        // a macro invoked by name (`json!`) is no item the index defines
        // (macro_rules is not indexed): only the import that brings it in
        // can be its answer, never a function or method of that name
        if reference.role == SymbolRole::Ref
            && reference.attributed
            && self.graph.lang_of(reference.file) == Some(Lang::Rust)
        {
            found.retain(|d| d.role == SymbolRole::Import);
        }
        if !found.is_empty() || self.graph.lang_of(reference.file) != Some(Lang::Python) {
            return found;
        }
        // python: a bare name no scope or import binds may still be a class
        // attribute read in the class body (`tag = to_json`), so fall back to
        // the methods around it
        self.file_defs
            .get(&(reference.file, reference.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|d| d.kind == SymbolKind::Method)
            .filter(|d| {
                d.scope
                    .is_some_and(|(lo, hi)| reference.start_byte >= lo && reference.start_byte < hi)
            })
            .collect()
    }

    fn resolve_names(&self, reference: &Symbol) -> Vec<&'g Symbol> {
        let g = self.graph;
        let lang = g.lang_of(reference.file);
        let all: &[&Symbol] = self
            .defs
            .get(&(family(lang), reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        // a callee or a path qualifier never sees the other namespace, so a
        // `mod x` cannot hide the `use ..::x` a glob brings in; copying only
        // when such a def is there keeps the common case free
        let in_ns: Vec<&Symbol>;
        let ns_ref = matches!(reference.kind, SymbolKind::PathRef | SymbolKind::CallRef);
        let other_ns = ns_ref && all.iter().any(|d| !d.kind.in_namespace_of(reference.kind));
        // a macro invoked by name (`json!`) never names a module of that name
        let macro_name = lang == Some(Lang::Rust)
            && reference.role == SymbolRole::Ref
            && reference.attributed
            && all.iter().any(|d| d.kind == SymbolKind::Module);
        let candidates: &[&Symbol] = if other_ns {
            in_ns = all
                .iter()
                .copied()
                .filter(|d| d.kind.in_namespace_of(reference.kind))
                .collect();
            &in_ns
        } else if macro_name {
            in_ns = all
                .iter()
                .copied()
                .filter(|d| d.kind != SymbolKind::Module)
                .collect();
            &in_ns
        } else {
            all
        };

        // rust `crate::a::helper`: the qualifier names the module to look in
        if lang == Some(Lang::Rust) {
            if let Some(prefix) = reference.module.as_deref() {
                // a qualified path may name a variant (`Enum::V`); merge only
                // when a variant of that name exists, which is rare
                return match self
                    .variant_defs
                    .get(&(family(lang), reference.name.as_str()))
                {
                    Some(variants) => {
                        let merged: Vec<&'g Symbol> =
                            candidates.iter().chain(variants).copied().collect();
                        self.resolve_qualified(reference, prefix, &merged)
                    }
                    None => self.resolve_qualified(reference, prefix, candidates),
                };
            }
        }

        // `ns.member` of a namespace import: look in the imported module
        if reference.module.is_some()
            && matches!(lang, Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript))
        {
            return self.resolve_ns_member(reference, candidates);
        }

        // a scoped def in the same file whose range covers the reference
        // shadows everything outer; the innermost (smallest) one wins.
        let same_file: &[&Symbol] = self
            .file_defs
            .get(&(reference.file, reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let python = lang == Some(Lang::Python);
        // js/ts: a module-level method (a class or object literal member) is
        // reached through its object; a function nested in a method also
        // carries the method kind but has a scope and is found above
        // go: a method is reached through a selector too, so `func (p *P) exec()`
        // must not capture a bare `exec` (the `os/exec` import)
        let by_object = python
            || matches!(
                lang,
                Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript | Lang::Go)
            );
        let innermost = same_file
            .iter()
            .copied()
            // python: a method is reached through an object, never by bare name
            .filter(|d| !(python && d.kind == SymbolKind::Method))
            // rust: a path qualifier (`ast` in `ast::Item`) is never a local
            // variable; generic params are bindings too but capitalized
            .filter(|d| {
                !(reference.kind == SymbolKind::PathRef
                    && d.kind == SymbolKind::Binding
                    && d.name.starts_with(|c: char| c.is_lowercase()))
            })
            .filter_map(|d| d.scope.map(|(lo, hi)| (d, lo, hi)))
            .filter(|(_, lo, hi)| reference.start_byte >= *lo && reference.start_byte < *hi)
            // python: a later def of the same name in one scope rebinds it, so
            // among equals the nearest def before the reference wins
            .min_by_key(|(d, lo, hi)| {
                let rebind = if python && d.start_byte <= reference.start_byte {
                    usize::MAX - d.start_byte
                } else {
                    usize::MAX
                };
                (hi - lo, rebind)
            });
        if let Some((def, lo, hi)) = innermost {
            if def.attributed {
                return self.cfg_twins(same_file, lo, hi);
            }
            // typescript declaration merging: a value and a type (or overload
            // signatures) with one name in one scope are one declaration
            if family(lang) == Some(Lang::TypeScript) {
                let mut merged: Vec<&Symbol> = same_file
                    .iter()
                    .copied()
                    .filter(|d| d.scope == Some((lo, hi)))
                    .collect();
                // a module-level const is scoped to the whole file while its
                // `type` twin is not; a type position names the type
                if reference.kind == SymbolKind::TypeRef {
                    merged.extend(
                        same_file
                            .iter()
                            .copied()
                            .filter(|d| d.scope.is_none() && is_type_def(d.kind)),
                    );
                }
                return merged;
            }
            return vec![def];
        }

        if lang == Some(Lang::Rust) {
            if let Some(imp) = self.block_import(reference) {
                let variant = self.imported_variant(reference, imp);
                if !variant.is_empty() {
                    return variant;
                }
                // followed like a module-level import, but only into loaded
                // modules: `use std::io::Write` in a fn must not widen to a
                // project `Write`
                if self.import_reaches_project(reference.file, imp) {
                    let found = self.resolve_imported(reference, &[imp], candidates, lang, false);
                    if !found.is_empty() {
                        return found;
                    }
                }
                return vec![imp];
            }
        }

        // a module-level def in the reference's own file wins next
        let local: Vec<&Symbol> = if lang == Some(Lang::Rust) {
            self.rust_local_defs(reference, same_file)
        } else {
            same_file
                .iter()
                .copied()
                .filter(|d| d.scope.is_none() && !(by_object && d.kind == SymbolKind::Method))
                .collect()
        };
        if !local.is_empty() {
            // go: a package cannot declare a name twice, so a same-named
            // top-level def in a sibling file is its build-tag twin
            // (`//go:build tag` / `!tag`); a use may reach either
            if lang == Some(Lang::Go) && local.iter().all(|d| d.container.is_none()) {
                let dir = g.raw_dir_of(reference.file);
                let mut all = local;
                all.extend(candidates.iter().copied().filter(|d| {
                    d.scope.is_none()
                        && d.container.is_none()
                        && d.file != reference.file
                        && g.raw_dir_of(d.file) == dir
                }));
                return all;
            }
            return local;
        }

        // go: every file in one directory is one package, so a top-level def
        // in a sibling file resolves without an import.
        if lang == Some(Lang::Go) {
            let dir = g.raw_dir_of(reference.file);
            let sibling: Vec<&Symbol> = candidates
                .iter()
                .copied()
                .filter(|d| {
                    d.scope.is_none() && d.container.is_none() && g.raw_dir_of(d.file) == dir
                })
                .collect();
            if !sibling.is_empty() {
                return sibling;
            }
        }

        // cross-file only if the referencing file imports the name. a
        // qualified import resolves through the module tree: its prefix names
        // a target module, and a file whose module path matches wins. when no
        // loaded file matches, fall back to any same-language file (the
        // permissive behavior for a flat set of files).
        let imports: &[&Symbol] = self
            .imports
            .get(&(reference.file, reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if imports.is_empty() {
            // rust: the name may come in through a `use path::*`
            if lang == Some(Lang::Rust) {
                return self.resolve_via_globs(reference, candidates);
            }
            return vec![];
        }
        // a bare npm package import never has a project definition behind it.
        let js_like = matches!(lang, Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript));
        if js_like
            && imports.iter().all(|imp| {
                imp.module.as_deref().is_some_and(|m| {
                    crate::module::is_bare_package_specifier(m)
                        && !self.graph.packages().is_workspace(m)
                })
            })
        {
            return imports.to_vec();
        }
        // a renamed dynamic binding (`{ b: c }`) looks up the exported name
        let renamed;
        let candidates = match imports.iter().find_map(|i| i.container.as_deref()) {
            Some(orig) if js_like => {
                renamed = self.defs.get(&(family(lang), orig));
                renamed.map_or(&[][..], Vec::as_slice)
            }
            _ => candidates,
        };
        // everything below depends only on the referencing file and the name,
        // so the many references to one imported name share one answer
        // (rust's re-export walk also reads the reference, so it is left out)
        if lang == Some(Lang::Rust) {
            return self.resolve_imported(reference, imports, candidates, lang, js_like);
        }
        if let Some(hit) = self
            .memo
            .imported
            .borrow()
            .get(&reference.file)
            .and_then(|m| m.get(reference.name.as_str()))
        {
            return hit.clone();
        }
        let found = self.resolve_imported(reference, imports, candidates, lang, js_like);
        self.memo
            .imported
            .borrow_mut()
            .entry(reference.file)
            .or_default()
            .insert(reference.name.clone(), found.clone());
        found
    }
}
