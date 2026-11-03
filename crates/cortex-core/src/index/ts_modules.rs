//! typescript/javascript cross-module lookups: members of a namespace import
//! (`ns.helper`) and names that a barrel (`index.ts` with `export *`) hands
//! on from a sibling file.

use std::collections::HashSet;

use super::Index;
use crate::types::{FileId, Symbol, SymbolKind};

impl<'g> Index<'g> {
    /// `ns.name` where `ns` is a namespace import: the module-level defs named
    /// like it in the imported module, or in the files a barrel module
    /// re-exports. Empty when the module is a package or not loaded.
    pub(super) fn resolve_ns_member(
        &self,
        reference: &Symbol,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let Some(spec) = reference.module.as_deref() else {
            return vec![];
        };
        let files = self.module_files(reference.file, spec);
        let found = module_level(candidates, &files);
        if found.is_empty() {
            return self.barrel_defs(&files, candidates);
        }
        found
    }

    /// the loaded files an import specifier points at
    pub(super) fn module_files(&self, file: FileId, spec: &str) -> HashSet<FileId> {
        self.target_module(file, spec)
            .and_then(|t| self.modules.get(t.as_slice()))
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }

    /// Defs a barrel re-exports: when a target file is an `index` module, the
    /// module-level defs under its directory. The graph keeps no `export *`
    /// edges, so the directory stands in for them.
    pub(super) fn barrel_defs(
        &self,
        files: &HashSet<FileId>,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let dirs: Vec<&str> = files
            .iter()
            .filter(|f| self.graph.is_index_file(**f))
            .map(|f| self.graph.raw_dir_of(*f))
            .collect();
        candidates
            .iter()
            .copied()
            .filter(|d| {
                d.scope.is_none()
                    && d.kind != SymbolKind::Method
                    && dirs
                        .iter()
                        .any(|dir| under_dir(self.graph.raw_dir_of(d.file), dir))
            })
            .collect()
    }
}

// module-level defs (no scope, no container) in one of `files`
fn module_level<'g>(candidates: &[&'g Symbol], files: &HashSet<FileId>) -> Vec<&'g Symbol> {
    candidates
        .iter()
        .copied()
        .filter(|d| d.scope.is_none() && d.kind != SymbolKind::Method && files.contains(&d.file))
        .collect()
}

// whether `dir` is `base` or below it
fn under_dir(dir: &str, base: &str) -> bool {
    base.is_empty() || dir == base || dir.strip_prefix(base).is_some_and(|r| r.starts_with('/'))
}
