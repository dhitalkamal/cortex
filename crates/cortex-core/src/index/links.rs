//! Bulk link views for the code graph: every import and every possible member
//! use in one pass, where find-usages answers one definition at a time.

use super::Index;
use crate::types::{FileId, Symbol, SymbolRole};

/// What the imports of a project bind or name.
pub struct ImportLinks<'g> {
    /// (import, def): the import line brings the def into its file
    pub bound: Vec<(&'g Symbol, &'g Symbol)>,
    /// (dynamic import, file): `import("./x")` names a module and binds nothing
    pub files: Vec<(&'g Symbol, FileId)>,
}

impl<'g> Index<'g> {
    /// (use, def) for each member use whose receiver type is unknown and which
    /// may reach the def by name: what find-usages tags "maybe".
    pub fn possible_member_uses(&self) -> Vec<(&'g Symbol, &'g Symbol)> {
        let mut out = Vec::new();
        for m in self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::MemberRef)
        {
            for d in self.member_targets(m).possible {
                out.push((m, d));
            }
        }
        out
    }

    /// The loaded files a go import path written in `file` names, other than
    /// `file` itself: every file of the in-project package, none for stdlib,
    /// third-party or unloaded paths.
    pub fn go_import_files(&self, file: FileId, path: &str) -> Vec<FileId> {
        let mut files: Vec<FileId> = self
            .target_module(file, path)
            .and_then(|t| self.modules.get(t.as_slice()))
            .and_then(|fs| fs.first())
            .and_then(|f| self.go_dir_files.get(self.graph.raw_dir_of(*f)))
            .into_iter()
            .flatten()
            .copied()
            .filter(|f| *f != file)
            .collect();
        files.sort();
        files
    }

    /// Every import resolved the way `Graph::importers_in` does, for all
    /// definitions at once.
    pub fn import_links(&self) -> ImportLinks<'g> {
        let mut links = ImportLinks {
            bound: Vec::new(),
            files: Vec::new(),
        };
        for imp in self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::Import)
        {
            if imp.name == crate::ts_dynamic::MARKER {
                let files = imp
                    .module
                    .as_deref()
                    .map(|m| self.module_files(imp.file, m));
                for &f in files.iter().flat_map(|f| f.iter()) {
                    if f != imp.file {
                        links.files.push((imp, f));
                    }
                }
                continue;
            }
            let as_use = Symbol {
                role: SymbolRole::Ref,
                module: None,
                scope: None,
                ..imp.clone()
            };
            let name = crate::graph::imported_name(imp);
            for d in self.resolve(&as_use) {
                if d.role == SymbolRole::Def && d.name == name {
                    links.bound.push((imp, d));
                }
            }
        }
        links
    }
}
