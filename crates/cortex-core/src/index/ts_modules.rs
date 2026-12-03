//! typescript/javascript cross-module lookups: members of a namespace import
//! (`ns.helper`) and names that a barrel (`index.ts` with `export *`) hands
//! on from a sibling file.

use std::collections::HashSet;
use std::rc::Rc;

use super::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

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
        // the specifier of an npm package has no project def: it stays on its
        // own import line, as a use of the same import does
        if reference.role == SymbolRole::Import && self.is_external_import(reference.file, spec) {
            return self
                .imports
                .get(&(reference.file, reference.name.as_str()))
                .into_iter()
                .flatten()
                .filter(|i| i.start_byte == reference.start_byte)
                .copied()
                .collect();
        }
        let files = self.module_files(reference.file, spec);
        let found = module_level(candidates, &files);
        if found.is_empty() {
            return self.barrel_defs(&files, candidates);
        }
        found
    }

    /// whether import specifier `spec` written in `file` names `target`
    pub fn specifier_reaches(&self, file: FileId, spec: &str, target: FileId) -> bool {
        self.module_files(file, spec).contains(&target)
    }

    /// the loaded files an import specifier points at
    pub(super) fn module_files(&self, file: FileId, spec: &str) -> Rc<HashSet<FileId>> {
        if let Some(hit) = self
            .memo
            .module_files
            .borrow()
            .get(&file)
            .and_then(|m| m.get(spec))
        {
            return Rc::clone(hit);
        }
        let files: Vec<FileId> = self
            .target_module(file, spec)
            .and_then(|t| self.modules.get(t.as_slice()))
            .map(|v| v.to_vec())
            .unwrap_or_default();
        let files: Rc<HashSet<FileId>> =
            Rc::new(self.alias_files(file, spec, files).into_iter().collect());
        self.memo
            .module_files
            .borrow_mut()
            .entry(file)
            .or_default()
            .insert(spec.to_string(), Rc::clone(&files));
        files
    }

    /// Module-level defs that `files` forward without defining: through their
    /// `export * from` edges, followed transitively; failing that, for an
    /// `index` module whose named re-exports the graph does not keep, the
    /// defs under its directory.
    pub(super) fn barrel_defs(
        &self,
        files: &HashSet<FileId>,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let reached = self.star_reach(files);
        let through = module_level(candidates, &reached);
        if !through.is_empty() {
            return through;
        }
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
                    && d.exported
                    && d.kind != SymbolKind::Method
                    && dirs
                        .iter()
                        .any(|dir| under_dir(self.graph.raw_dir_of(d.file), dir))
            })
            .collect()
    }

    /// The files `export * from` leads to from `files`, transitively and
    /// without the starting files themselves (cycles end at a visited file).
    fn star_reach(&self, files: &HashSet<FileId>) -> Rc<HashSet<FileId>> {
        let mut key: Vec<FileId> = files.iter().copied().collect();
        key.sort_unstable();
        if let Some(hit) = self.memo.star_reach.borrow().get(&key) {
            return Rc::clone(hit);
        }
        let reached = Rc::new(self.star_reach_uncached(files));
        self.memo
            .star_reach
            .borrow_mut()
            .insert(key, Rc::clone(&reached));
        reached
    }

    fn star_reach_uncached(&self, files: &HashSet<FileId>) -> HashSet<FileId> {
        let mut seen: HashSet<FileId> = files.clone();
        let mut reached = HashSet::new();
        let mut todo: Vec<FileId> = files.iter().copied().collect();
        while let Some(f) = todo.pop() {
            for edge in self.imports.get(&(f, "*")).into_iter().flatten() {
                let Some(spec) = edge.module.as_deref() else {
                    continue;
                };
                for &t in self.module_files(f, spec).iter() {
                    if seen.insert(t) {
                        reached.insert(t);
                        todo.push(t);
                    }
                }
            }
        }
        reached
    }
}

// module-level defs (no scope, no container) in one of `files`
fn module_level<'g>(candidates: &[&'g Symbol], files: &HashSet<FileId>) -> Vec<&'g Symbol> {
    candidates
        .iter()
        .copied()
        .filter(|d| {
            d.scope.is_none()
                && d.exported
                && d.kind != SymbolKind::Method
                && files.contains(&d.file)
        })
        .collect()
}

// whether `dir` is `base` or below it
pub(super) fn under_dir(dir: &str, base: &str) -> bool {
    base.is_empty() || dir == base || dir.strip_prefix(base).is_some_and(|r| r.starts_with('/'))
}
