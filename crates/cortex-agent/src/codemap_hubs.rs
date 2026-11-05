//! Hubs: the most-referenced files and symbols under a root.

use std::collections::BTreeMap;

use cortex_core::index::Index;

use crate::agent::Agent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hubs {
    /// (root-relative path, incoming cross-file references), top n
    pub files: Vec<(String, usize)>,
    /// (symbol name, resolved usages summed over same-named defs), top n
    pub symbols: Vec<(String, usize)>,
}

/// count desc, then key asc; zero counts are dropped; cut to n
fn top(m: BTreeMap<String, usize>, n: usize) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = m.into_iter().filter(|&(_, c)| c > 0).collect();
    // BTreeMap iteration is already key-ascending and the sort is stable
    v.sort_by_key(|&(_, c)| std::cmp::Reverse(c));
    v.truncate(n);
    v
}

impl Agent {
    /// Most-referenced files and symbols among the open files under `root`.
    /// Files count only references from other files; symbols count every
    /// resolved usage. Definitions and usages outside `root` are ignored.
    pub fn hubs(&self, root: &str, n: usize) -> Hubs {
        let engine = &self.engine;
        let graph = engine.graph();
        let index = Index::new(graph);
        let res = index.resolve_all();
        let prefix = format!("{}/", root.trim_end_matches('/'));

        let mut files: BTreeMap<String, usize> = BTreeMap::new();
        let mut symbols: BTreeMap<String, usize> = BTreeMap::new();
        for def in graph.definitions() {
            if def.kind == cortex_core::SymbolKind::Field {
                continue;
            }
            let Some(path) = engine.path_of(def.file) else {
                continue;
            };
            let Some(rel) = path.strip_prefix(&prefix) else {
                continue;
            };
            let (mut total, mut cross) = (0, 0);
            for u in res.usages_of(&def) {
                // a usage in a file outside root does not count anywhere
                let Some(upath) = engine.path_of(u.file) else {
                    continue;
                };
                if !upath.starts_with(&prefix) {
                    continue;
                }
                total += 1;
                if u.file != def.file {
                    cross += 1;
                }
            }
            *symbols.entry(def.name.clone()).or_insert(0) += total;
            *files.entry(rel.to_string()).or_insert(0) += cross;
        }
        Hubs {
            files: top(files, n),
            symbols: top(symbols, n),
        }
    }
}
