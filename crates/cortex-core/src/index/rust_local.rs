//! rust same-file resolution rules: cfg twins, block-scoped imports, and which
//! module-level items a reference can mean.

use std::collections::HashSet;

use super::Index;
use crate::types::{FileId, Symbol, SymbolKind};

impl<'g> Index<'g> {
    /// `#[cfg]` twins declared in one block are alternatives: all of them are
    /// what a reference to the name means.
    pub(super) fn cfg_twins(
        &self,
        same_file: &[&'g Symbol],
        lo: usize,
        hi: usize,
    ) -> Vec<&'g Symbol> {
        same_file
            .iter()
            .copied()
            .filter(|d| d.attributed && d.scope == Some((lo, hi)))
            .collect()
    }

    /// A `use` inside a block wins over module-level items there.
    pub(super) fn block_import(&self, reference: &Symbol) -> Option<&'g Symbol> {
        self.imports
            .get(&(reference.file, reference.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter_map(|i| i.scope.map(|(lo, hi)| (i, lo, hi)))
            .filter(|(_, lo, hi)| reference.start_byte >= *lo && reference.start_byte < *hi)
            .min_by_key(|(_, lo, hi)| hi - lo)
            .map(|(i, _, _)| i)
    }

    /// Whether an import's module path names files that are loaded.
    pub(super) fn import_reaches_project(&self, file: FileId, import: &Symbol) -> bool {
        import
            .module
            .as_deref()
            .and_then(|m| self.target_module(file, m))
            .is_some_and(|t| self.modules.contains_key(t.as_slice()))
    }

    /// Module-level defs in the reference's file. An impl member is not a
    /// module-level name, so it never hides an import of the same name
    /// (`use std::fmt;` next to `fn fmt`); a `mod x;` lives in the module
    /// namespace, so a value use of `x` means the import.
    pub(super) fn rust_local_defs(
        &self,
        reference: &Symbol,
        same_file: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let imported = self
            .imports
            .contains_key(&(reference.file, reference.name.as_str()));
        same_file
            .iter()
            .copied()
            .filter(|d| {
                d.scope.is_none()
                    && !(imported
                        && (d.container.is_some()
                            || (d.kind == SymbolKind::Module && !reference.quiet)))
            })
            .collect()
    }

    /// A rust name imported from a project module that holds no definition of
    /// it: follow re-exports, else bind to the module's own outside import, a
    /// module import, or the import itself when a macro or glob may define it.
    pub(super) fn rust_reexported(
        &self,
        reference: &Symbol,
        files: &[FileId],
        imports: &[&'g Symbol],
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let name = reference.name.as_str();
        let found = self.defs_through_reexports(files, name, candidates, &mut HashSet::new());
        if !found.is_empty() {
            return found;
        }
        // `use super::swap;` names an outside import of the parent module
        let theirs: Vec<&Symbol> = files
            .iter()
            .flat_map(|f| self.imports.get(&(*f, name)).into_iter().flatten())
            .copied()
            .filter(|imp| !self.import_targets_project(imp))
            .collect();
        if !theirs.is_empty() {
            return theirs;
        }
        // `use crate::symbols;` names a module, not a definition
        let modules = self.imports_of_modules(reference.file, imports);
        if !modules.is_empty() {
            return modules;
        }
        // an item-level macro or glob in the chain may define the name
        if self.chain_is_opaque(files, name, &mut HashSet::new()) {
            return imports.to_vec();
        }
        vec![]
    }
}
