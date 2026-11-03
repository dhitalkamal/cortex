//! Where import prefixes point: a file's module path, the module an import
//! prefix names (tsconfig aliases, workspace packages, the language's own
//! grammar), and per-definition import counts for the outline.

use std::collections::{HashMap, HashSet};

use super::Index;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolRole};

impl<'g> Index<'g> {
    /// A file's module path: a rust `#[path]` declaration's, else its own.
    pub(super) fn module_of(&self, file: FileId) -> &[String] {
        self.module_overrides
            .get(&file)
            .map(Vec::as_slice)
            .unwrap_or_else(|| self.graph.module_of(file))
    }

    /// The module path an import prefix in `file` points at: a tsconfig path
    /// alias first (ts/tsx), then the language's own import grammar.
    pub(super) fn target_module(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        if let Some(hit) = self
            .memo
            .target_module
            .borrow()
            .get(&file)
            .and_then(|m| m.get(prefix))
        {
            return hit.clone();
        }
        let found = self.target_module_uncached(file, prefix);
        self.memo
            .target_module
            .borrow_mut()
            .entry(file)
            .or_default()
            .insert(prefix.to_string(), found.clone());
        found
    }

    fn target_module_uncached(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let g = self.graph;
        let lang = g.lang_of(file)?;
        if matches!(lang, Lang::TypeScript | Lang::Tsx) {
            if let Some(t) = g.ts_aliases().resolve(prefix) {
                return Some(t);
            }
        }
        // a workspace package named by a bare specifier: its exports map
        if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
            if let Some(cands) = g.packages().resolve(prefix) {
                return cands
                    .iter()
                    .find(|c| self.modules.contains_key(*c))
                    .or(cands.first())
                    .cloned();
            }
        }
        crate::module::resolve_import(self.module_of(file), g.dir_of(file), prefix, lang)
    }

    /// Whether a qualified import names a module that is one of the loaded
    /// files.
    pub fn import_targets_project(&self, import: &Symbol) -> bool {
        import
            .module
            .as_deref()
            .and_then(|prefix| self.target_module(import.file, prefix))
            .is_some_and(|t| self.modules.contains_key(t.as_slice()))
    }

    /// Imports that bring each definition into another file, keyed by the
    /// definition's (file, start byte): one per importing line. Kept apart
    /// from `Resolution` so diagnostics do not pay for it.
    pub fn import_counts(&self) -> HashMap<(FileId, usize), usize> {
        let mut out: HashMap<(FileId, usize), usize> = HashMap::new();
        for imp in self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::Import)
        {
            // resolve the imported name as a use in the importing file; the
            // resolver already follows the import (and rust re-exports)
            let as_use = Symbol {
                role: SymbolRole::Ref,
                module: None,
                scope: None,
                ..imp.clone()
            };
            let mut seen: HashSet<(FileId, usize)> = HashSet::new();
            for d in self.resolve(&as_use) {
                if d.role == SymbolRole::Def
                    && d.file != imp.file
                    && seen.insert((d.file, d.start_byte))
                {
                    *out.entry((d.file, d.start_byte)).or_default() += 1;
                }
            }
        }
        out
    }
}
