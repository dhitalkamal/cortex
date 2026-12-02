//! Python re-export chains: `from pkg import name` where `pkg` defines no
//! `name` itself but imports it from another module (a package `__init__`
//! gathering its submodules, a flask-style `database.py` forwarding `db`).
//! The walk follows each module's own import of the name to the real def.

use std::collections::HashSet;

use super::Index;
use crate::types::{FileId, Symbol};

impl<'g> Index<'g> {
    /// The module-level defs a python name reaches through the re-exports of
    /// `files`. A chain that leaves the project, or loops, finds nothing.
    pub(super) fn python_reexported(&self, name: &str, files: &[FileId]) -> Vec<&'g Symbol> {
        let mut seen = HashSet::new();
        self.python_chain(name, files, &mut seen)
    }

    fn python_chain(
        &self,
        name: &str,
        files: &[FileId],
        seen: &mut HashSet<FileId>,
    ) -> Vec<&'g Symbol> {
        let mut files = files.to_vec();
        files.sort_unstable();
        let mut out: Vec<&'g Symbol> = Vec::new();
        for f in files {
            if !seen.insert(f) {
                continue;
            }
            let defs = self.module_level_named(f, name);
            if !defs.is_empty() {
                out.extend(defs);
                continue;
            }
            let Some(imps) = self.imports.get(&(f, name)) else {
                continue;
            };
            // an alias (`import x as y`) hides the original name
            let next: Vec<FileId> = imps
                .iter()
                .filter(|imp| !imp.quiet)
                .filter_map(|imp| imp.module.as_deref())
                .filter_map(|prefix| {
                    let key = self.target_module(f, prefix)?;
                    self.modules.get(key.as_slice()).cloned()
                })
                .flatten()
                .collect();
            out.extend(self.python_chain(name, &next, seen));
        }
        out
    }
}
