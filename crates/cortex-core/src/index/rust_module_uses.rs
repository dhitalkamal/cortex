//! rust `mod x;` uses: a path that goes through a module (`use crate::x::T`,
//! `x::f()`, `crate::a::x::f()`) is a use of every module along it.

use std::collections::{HashMap, HashSet};

use super::Index;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

type Usages<'g> = super::fxmap::FastMap<(FileId, usize), Vec<&'g Symbol>>;

impl<'g> Index<'g> {
    /// Add each rust import or qualified reference as a use of the module
    /// declarations its path passes through.
    pub(super) fn add_module_uses(&self, usages: &mut Usages<'g>) {
        let g = self.graph;
        let mut decls: HashMap<Vec<String>, Vec<&'g Symbol>> = HashMap::new();
        for s in g.symbols().filter(|s| {
            s.role == SymbolRole::Def
                && s.kind == SymbolKind::Module
                && s.inline_mod.is_none()
                && g.lang_of(s.file) == Some(Lang::Rust)
        }) {
            let mut path = self.module_of(s.file).to_vec();
            path.push(s.name.clone());
            decls.entry(path).or_default().push(s);
        }
        if decls.is_empty() {
            return;
        }
        let mut cache: HashMap<(FileId, &str), Option<Vec<String>>> = HashMap::new();
        for s in g
            .symbols()
            .filter(|s| g.lang_of(s.file) == Some(Lang::Rust))
        {
            let is_import = s.role == SymbolRole::Import;
            let Some(prefix) = s
                .module
                .as_deref()
                .filter(|_| is_import || s.role == SymbolRole::Ref)
            else {
                continue;
            };
            let target = cache
                .entry((s.file, prefix))
                .or_insert_with(|| self.qualified_target(s.file, prefix))
                .clone();
            let Some(mut path) = target else {
                continue;
            };
            // `use crate::util;` imports the module itself
            let own = is_import.then(|| {
                let mut p = path.clone();
                p.push(s.name.clone());
                p
            });
            for k in 1..=path.len() {
                self.mark(&decls, &path[..k], s, usages);
            }
            if let Some(p) = own {
                path = p;
                self.mark(&decls, &path, s, usages);
            }
        }
    }

    /// `use axum::http; use http::{Request, ..};`: the second path starts at
    /// the name the first import binds, so that import is used.
    pub(super) fn mark_path_head_imports(&self, used: &mut HashSet<(FileId, usize)>) {
        for s in self.graph.symbols().filter(|s| {
            s.role == SymbolRole::Import && self.graph.lang_of(s.file) == Some(Lang::Rust)
        }) {
            let Some(head) = s.module.as_deref().and_then(|m| m.split("::").next()) else {
                continue;
            };
            if matches!(head, "crate" | "self" | "super") {
                continue;
            }
            for imp in self.imports.get(&(s.file, head)).into_iter().flatten() {
                if imp.inline_mod == s.inline_mod {
                    used.insert((imp.file, imp.start_byte));
                }
            }
        }
    }

    fn mark(
        &self,
        decls: &HashMap<Vec<String>, Vec<&'g Symbol>>,
        path: &[String],
        by: &'g Symbol,
        usages: &mut Usages<'g>,
    ) {
        for d in decls.get(path).into_iter().flatten() {
            let list = usages.entry((d.file, d.start_byte)).or_default();
            if !list.iter().any(|u| std::ptr::eq(*u, by)) {
                list.push(by);
            }
        }
    }
}
