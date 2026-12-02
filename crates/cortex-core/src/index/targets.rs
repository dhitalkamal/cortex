//! Where import prefixes point: a file's module path, the module an import
//! prefix names (tsconfig aliases, workspace packages, the language's own
//! grammar), and per-definition import counts for the outline.

use std::collections::{HashMap, HashSet};

use super::Index;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl<'g> Index<'g> {
    /// A file's module path: a rust `#[path]` declaration's, else its own.
    /// A file's module path as resolution sees it: crate-prefixed inside a
    /// crate, with `#[path]` overrides applied.
    pub fn module_path_of(&self, file: FileId) -> Vec<String> {
        self.module_of(file).to_vec()
    }

    pub(super) fn module_of(&self, file: FileId) -> &[String] {
        if let Some(key) = self.crate_modules.get(&file) {
            return key;
        }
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

    /// Narrow `files` (all sharing the aliased module path) to the ones in the
    /// directory the nearest tsconfig alias names. Nothing left keeps all.
    pub(super) fn alias_files(&self, file: FileId, spec: &str, files: Vec<FileId>) -> Vec<FileId> {
        let g = self.graph;
        if spec.starts_with('.') {
            return self.relative_files(file, spec, files);
        }
        if let Some(dir) = g.packages().package_dir(spec) {
            return self.workspace_files(dir, files);
        }
        if files.len() < 2 || !matches!(g.lang_of(file), Some(Lang::TypeScript | Lang::Tsx)) {
            return files;
        }
        let Some(path) = g.ts_aliases().target_path_for(g.raw_dir_of(file), spec) else {
            return files;
        };
        let parent = path.rsplit_once('/').map_or("", |(d, _)| d);
        let near: Vec<FileId> = files
            .iter()
            .copied()
            .filter(|f| matches!(g.raw_dir_of(*f), d if d == parent || d == path))
            .collect();
        if near.is_empty() {
            files
        } else {
            near
        }
    }

    fn target_module_uncached(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let g = self.graph;
        let lang = g.lang_of(file)?;
        if matches!(lang, Lang::TypeScript | Lang::Tsx) {
            if let Some(t) = g.ts_aliases().resolve_for(g.raw_dir_of(file), prefix) {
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
        if lang == Lang::Go {
            return self.go_package_module(file, prefix);
        }
        if lang == Lang::Rust {
            return self.rust_target(file, prefix);
        }
        let found =
            crate::module::resolve_import(self.module_of(file), g.dir_of(file), prefix, lang)?;
        if lang == Lang::Python && !prefix.starts_with('.') {
            return Some(self.python_absolute_key(file, found));
        }
        Some(found)
    }

    /// A python absolute import's module key. Files loaded under an absolute
    /// root have keys longer than the dotted path (`tmp/x/pkg/lib` for
    /// `pkg.lib`), so when the path is not a key itself, take the loaded key
    /// that ends with it: the one sharing the longest prefix with the
    /// importing file, smallest key on a tie so the pick is deterministic.
    fn python_absolute_key(&self, file: FileId, path: Vec<String>) -> Vec<String> {
        if self.modules.contains_key(&path) {
            return path;
        }
        let Some(cands) = path.last().and_then(|l| self.py_tails.get(l)) else {
            return path;
        };
        let here = self.module_of(file);
        // a bare name is a source-root module only; a dotted path may sit anywhere
        let dir = self.graph.raw_dir_of(file);
        let one = path.len() == 1;
        let shared = |k: &Vec<String>| k.iter().zip(here).take_while(|(a, b)| a == b).count();
        cands
            .iter()
            .filter(|k| k.ends_with(&path))
            .filter(|k| !one || self.py_roots.at_root(k, dir))
            .max_by(|a, b| shared(a).cmp(&shared(b)).then_with(|| b.cmp(a)))
            .cloned()
            .unwrap_or(path)
    }

    /// A rust path's target module, crate aware: a head naming a workspace
    /// crate (`my_core::routing`) is that crate's root; anything else is
    /// resolved as before and, for a file inside a crate, kept in that crate
    /// (`crate::a` is this crate's `a`, never another crate's).
    fn rust_target(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let g = self.graph;
        let (head, rest) = prefix.split_once("::").unwrap_or((prefix, ""));
        if !matches!(head, "crate" | "self" | "super") && g.is_crate(head) {
            let rest: Vec<String> = rest
                .split("::")
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            return Some(crate::index::crate_key(head, &rest));
        }
        let found = crate::module::resolve_import(
            self.module_of(file),
            g.dir_of(file),
            prefix,
            Lang::Rust,
        )?;
        match g.crate_of(file) {
            Some(name) if !found.first().is_some_and(|s| s.starts_with("crate:")) => {
                Some(crate::index::crate_key(name, &found))
            }
            _ => Some(found),
        }
    }

    /// A go import path as the module path of a file in the package it names:
    /// the path under the owning go.mod's module, joined onto its directory.
    /// Stdlib and external paths have no such prefix and give `None`.
    fn go_package_module(&self, file: FileId, import: &str) -> Option<Vec<String>> {
        let (mod_dir, module) = self.graph.go_mod_of(self.graph.raw_dir_of(file))?;
        let rest = import.strip_prefix(module)?;
        let rest = if rest.is_empty() {
            rest
        } else {
            rest.strip_prefix('/')?
        };
        let dir = crate::module::raw_path_key(&format!("{mod_dir}/{rest}"));
        self.go_pkgs.get(&dir).cloned()
    }

    /// Whether a qualified import names a module that is one of the loaded
    /// files.
    pub fn import_targets_project(&self, import: &Symbol) -> bool {
        // an import from another crate of the workspace binds like an
        // external one: crate-root `#[macro_export]` macros, renamed
        // re-exports and aliases across crates are not modeled, and an
        // external binding is what keeps them from reading as unused or
        // unresolved. Paths outside imports still resolve across crates.
        if self.is_cross_crate_import(import) {
            return false;
        }
        import
            .module
            .as_deref()
            .and_then(|prefix| self.target_module(import.file, prefix))
            .is_some_and(|t| self.modules.contains_key(t.as_slice()))
    }

    /// The loaded files an import's module path names, whatever the binding
    /// is called (`import { v as w } from "./a"` still names `a`). Empty for
    /// outside or cross-crate paths.
    pub fn import_files(&self, import: &Symbol) -> Vec<FileId> {
        if self.is_cross_crate_import(import) {
            return vec![];
        }
        import
            .module
            .as_deref()
            .and_then(|prefix| self.target_module(import.file, prefix))
            .and_then(|t| self.modules.get(t.as_slice()))
            .map(|files| {
                files
                    .iter()
                    .copied()
                    .filter(|f| *f != import.file)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// An import whose path starts at another crate of this workspace.
    pub(super) fn is_cross_crate_import(&self, import: &Symbol) -> bool {
        let Some(head) = import
            .module
            .as_deref()
            .map(|m| m.split("::").next().unwrap_or(m))
        else {
            return false;
        };
        self.graph.is_crate(head) && self.graph.crate_of(import.file) != Some(head)
    }

    /// A rust import whose path starts at a crate that is not part of the
    /// workspace (`std`, `nix`): not `crate` / `self` / `super`, not a
    /// workspace crate, and no loaded module of that written path.
    pub(super) fn is_outside_crate_import(&self, file: FileId, import: &Symbol) -> bool {
        let Some(module) = import.module.as_deref() else {
            return false;
        };
        let head = module.split("::").next().unwrap_or(module);
        // a name the file itself brings in (`mod utils;`, `use a as utils;`)
        // is a local module, not a crate
        let local = self
            .file_defs
            .get(&(file, head))
            .is_some_and(|v| v.iter().any(|d| d.kind == SymbolKind::Module))
            || self.imports.contains_key(&(file, head));
        !matches!(head, "crate" | "self" | "super")
            && !local
            && !self.graph.is_crate(head)
            && !self
                .qualified_target(file, module)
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

impl<'g> Index<'g> {
    /// The files a `mod x;` declaration brings in (`x.rs`, `x/mod.rs`, or a
    /// `#[path]` target), found through the same crate-aware module map
    /// resolution uses. Empty for an inline `mod x { .. }`, which has no file
    /// of its own, and for anything that is not a module.
    pub fn module_decl_files(&self, decl: &Symbol) -> Vec<FileId> {
        if decl.kind != SymbolKind::Module {
            return vec![];
        }
        let mut target = self.module_of(decl.file).to_vec();
        target.push(decl.name.clone());
        let files = self
            .modules
            .get(&target)
            .into_iter()
            .flatten()
            .copied()
            .filter(|f| *f != decl.file)
            .collect();
        self.in_target_of(decl.file, files)
    }

    /// The files of the loaded module a rust path names (`crate::a`, a
    /// workspace crate's name), as written in `file`. A package with a
    /// library and binary targets keys both under one crate, so the files
    /// that share `file`'s own target win, then a library root.
    pub fn rust_path_files(&self, file: FileId, path: &str) -> Vec<FileId> {
        // `use std::fmt::{self}` binds `fmt` to the outside module, even in a
        // file whose own module is also called `fmt`
        let head = path.split("::").next().unwrap_or(path);
        if !matches!(head, "crate" | "self" | "super") {
            let bound = self.imports.get(&(file, head));
            if bound.is_some_and(|v| {
                !v.is_empty() && v.iter().all(|i| self.is_outside_crate_import(file, i))
            }) {
                return vec![];
            }
        }
        let mut files: Vec<FileId> = self
            .qualified_target(file, path)
            .and_then(|t| self.modules.get(t.as_slice()))
            .cloned()
            .unwrap_or_default();
        files = self.module_path_files(file, path, files);
        if files.len() > 1 {
            let lib: Vec<FileId> = files
                .iter()
                .copied()
                .filter(|f| {
                    self.graph
                        .raw_paths()
                        .any(|(id, p)| id == f && p.ends_with("lib.rs"))
                })
                .collect();
            if !lib.is_empty() {
                files = lib;
            }
        }
        files.sort_unstable();
        files
    }
}
