//! Resolving a name through the imports that bring it into a file: the
//! imported module's definitions, rust re-export chains, js/ts barrels, and
//! the local binding of an import the model cannot follow.

use std::collections::HashSet;

use super::Index;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind};

impl<'g> Index<'g> {
    /// The cross-file tail of `resolve_names`: the name is imported, so look
    /// for its definition in the module the import names.
    pub(super) fn resolve_imported(
        &self,
        reference: &Symbol,
        imports: &[&'g Symbol],
        candidates: &[&'g Symbol],
        lang: Option<Lang>,
        js_like: bool,
    ) -> Vec<&'g Symbol> {
        // js/ts: a default import follows its module's default export, never
        // a same-named def elsewhere; named imports go on as before
        if js_like && imports.iter().any(|i| i.quiet) {
            let (defaults, named): (Vec<&Symbol>, Vec<&Symbol>) =
                imports.iter().copied().partition(|i| i.quiet);
            let mut out = self.resolve_default_imports(reference, &defaults);
            if !named.is_empty() {
                out.extend(self.resolve_imported(reference, &named, candidates, lang, js_like));
            }
            out.dedup_by_key(|d| (d.file, d.start_byte));
            return out;
        }
        let target_files: HashSet<FileId> = imports
            .iter()
            .filter_map(|imp| imp.module.as_deref())
            .filter_map(|prefix| {
                let files = self
                    .target_module(reference.file, prefix)
                    .and_then(|t| self.modules.get(t.as_slice()))?;
                // a library and a binary share the crate root key
                let files = self.alias_files(reference.file, prefix, files.clone());
                Some(self.module_path_files(reference.file, prefix, files))
            })
            .flatten()
            .collect();
        // cross-language files may share a module path, but candidates are
        // language-filtered, so they never produce a cross-language match.
        let precise = !target_files.is_empty();
        // rust: every import comes from a crate outside the workspace, so no
        // project item of the same name is the one meant
        if !precise
            && lang == Some(Lang::Rust)
            && imports
                .iter()
                .all(|imp| self.is_outside_crate_import(reference.file, imp))
        {
            return imports.to_vec();
        }
        // python: an import whose module is not a loaded file (stdlib, third
        // party, a missing relative module) binds to itself, so no project
        // def of the same name is the one meant
        if !precise
            && lang == Some(Lang::Python)
            && imports
                .iter()
                .all(|imp| self.python_import_unloaded(reference.file, imp))
        {
            return imports.to_vec();
        }
        let found: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| {
                d.scope.is_none()
                    && (d.exported || !js_like)
                    && d.file != reference.file
                    && (!precise || target_files.contains(&d.file))
            })
            .collect();
        // rust: the imported module may only re-export the name (`pub use`)
        if found.is_empty() && precise && lang == Some(Lang::Rust) {
            let mut files: Vec<FileId> = target_files.into_iter().collect();
            files.sort();
            let through = self.rust_reexported(reference, &files, imports, candidates);
            // a cross-crate import the model cannot follow (a crate-root
            // `#[macro_export]` macro, an alias) binds like an external one
            // and so does an alias (`use a::B as C`), whose original name the
            // model does not keep (a quiet rust import)
            if through.is_empty()
                && imports
                    .iter()
                    .any(|i| i.quiet || self.is_cross_crate_import(i))
            {
                return imports.to_vec();
            }
            return through;
        }
        // python: the imported module may only re-export the name
        if found.is_empty() && precise && lang == Some(Lang::Python) {
            let files: Vec<FileId> = target_files.iter().copied().collect();
            let through = self.python_reexported(&reference.name, &files);
            if !through.is_empty() {
                return through;
            }
        }
        // js/ts: the imported module may be a barrel that re-exports the name
        if found.is_empty() && precise && js_like {
            let through: Vec<&Symbol> = self
                .barrel_defs(&target_files, candidates)
                .into_iter()
                .filter(|d| d.file != reference.file)
                .collect();
            if !through.is_empty() {
                return through;
            }
        }
        // an import of an external module still binds its name: with no
        // project definition behind it, the reference resolves to the import.
        // rust: an import of an enum variant by name reaches the variant
        if found.is_empty() && lang == Some(Lang::Rust) {
            let variants: Vec<&Symbol> = imports
                .iter()
                .flat_map(|imp| self.imported_variant(reference, imp))
                .collect();
            if !variants.is_empty() {
                return variants;
            }
        }
        if found.is_empty() && (js_like || lang.is_some_and(|l| l.imports_bind_locally())) {
            return imports.to_vec();
        }
        found
    }
    /// A python import whose module is not a loaded file. A plain
    /// `import a.b` records no module, so its first segment is the one looked
    /// up; `from . import x` names the package itself.
    fn python_import_unloaded(&self, file: FileId, imp: &Symbol) -> bool {
        let prefix = match imp.module.as_deref() {
            Some("") => return false,
            Some(m) => m,
            None => imp.name.as_str(),
        };
        self.target_module(file, prefix)
            .is_none_or(|t| !self.modules.contains_key(t.as_slice()))
    }

    /// The defs a js/ts default import reaches: the default export of each
    /// module it names. A module the project does not hold, or one whose
    /// default is anonymous, leaves the import as the local binding.
    fn resolve_default_imports(
        &self,
        reference: &Symbol,
        imports: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let mut out: Vec<&'g Symbol> = Vec::new();
        for imp in imports {
            let Some(spec) = imp.module.as_deref() else {
                continue;
            };
            let mut files: Vec<FileId> = self
                .module_files(reference.file, spec)
                .iter()
                .copied()
                .collect();
            files.sort_unstable();
            for f in files {
                if f == reference.file {
                    continue;
                }
                let Some(name) = self.graph.default_export_of(f) else {
                    continue;
                };
                out.extend(self.module_level_named(f, name));
            }
        }
        if out.is_empty() {
            return imports.to_vec();
        }
        out
    }

    /// The module-level defs of one name in a file: items, or failing those
    /// the widest-scoped binding (`const x = ..` at the top of a module).
    pub(super) fn module_level_named(&self, file: FileId, name: &str) -> Vec<&'g Symbol> {
        let defs: &[&Symbol] = self
            .file_defs
            .get(&(file, name))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let items: Vec<&Symbol> = defs
            .iter()
            .copied()
            .filter(|d| d.scope.is_none() && d.kind != SymbolKind::Method)
            .collect();
        if !items.is_empty() {
            return items;
        }
        let widest = defs
            .iter()
            .filter(|d| d.kind == SymbolKind::Binding)
            .filter_map(|d| d.scope)
            .map(|(lo, hi)| hi - lo)
            .max();
        defs.iter()
            .copied()
            .filter(|d| d.kind == SymbolKind::Binding && d.scope.map(|(lo, hi)| hi - lo) == widest)
            .collect()
    }
}
