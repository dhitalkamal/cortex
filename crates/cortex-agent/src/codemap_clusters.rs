//! Names for reference-graph communities: "<dominant dir>:<top symbol>".

use std::collections::BTreeMap;

use cortex_core::index::Index;
use cortex_core::louvain::louvain;
use cortex_core::refgraph::file_graph;

use crate::agent::Agent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cluster {
    pub name: String,
    /// root-relative member paths, sorted
    pub files: Vec<String>,
    /// most-referenced symbol defined in the cluster, if any
    pub top_symbol: Option<String>,
}

/// directory part of a root-relative path, "." for files at the root
fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(".", |(d, _)| d)
}

/// key with the highest count; ties go to the smallest key (BTreeMap order,
/// and the first of equals wins)
fn best(m: &BTreeMap<&str, usize>) -> Option<String> {
    let mut top: Option<(&str, usize)> = None;
    for (&k, &n) in m {
        if top.is_none_or(|(_, bn)| n > bn) {
            top = Some((k, n));
        }
    }
    top.map(|(k, _)| k.to_string())
}

impl Agent {
    /// Communities of the reference graph over the open files under `root`.
    pub fn clusters(&self, root: &str) -> Vec<Cluster> {
        let engine = &self.engine;
        let graph = engine.graph();
        let index = Index::new(graph);
        let res = index.resolve_all();
        let fg = file_graph(engine, &res);

        // keep only files under root; remap indices so louvain sees just them
        let prefix = format!("{}/", root.trim_end_matches('/'));
        let mut remap: BTreeMap<usize, usize> = BTreeMap::new();
        let mut rels: Vec<&str> = Vec::new();
        let mut abs: Vec<&str> = Vec::new();
        for (i, p) in fg.files.iter().enumerate() {
            if let Some(rel) = p.strip_prefix(&prefix) {
                remap.insert(i, rels.len());
                rels.push(rel);
                abs.push(p);
            }
        }
        let mut edges: BTreeMap<(usize, usize), u32> = BTreeMap::new();
        for (&(a, b), &w) in &fg.edges {
            if let (Some(&a), Some(&b)) = (remap.get(&a), remap.get(&b)) {
                edges.insert((a, b), w);
            }
        }
        let ids = louvain(rels.len(), &edges);

        // group member indices per cluster id; ids are numbered by smallest
        // member and indices ascend in path order, so iteration is by path
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, &c) in ids.iter().enumerate() {
            groups.entry(c).or_default().push(i);
        }

        // usage count per defined name, per member file index
        let mut uses: BTreeMap<usize, BTreeMap<String, usize>> = BTreeMap::new();
        for def in graph.definitions() {
            if def.kind == cortex_core::SymbolKind::Field {
                continue;
            }
            let Some(path) = engine.path_of(def.file) else {
                continue;
            };
            let Ok(k) = abs.binary_search(&path.as_str()) else {
                continue;
            };
            let n = res.usages_of(&def).len();
            *uses
                .entry(k)
                .or_default()
                .entry(def.name.clone())
                .or_insert(0) += n;
        }

        let mut taken: BTreeMap<String, usize> = BTreeMap::new();
        let mut clusters: Vec<Cluster> = Vec::new();
        for members in groups.values() {
            let mut dirs: BTreeMap<&str, usize> = BTreeMap::new();
            let mut syms: BTreeMap<&str, usize> = BTreeMap::new();
            for &m in members {
                *dirs.entry(dir_of(rels[m])).or_insert(0) += 1;
                for (name, &n) in uses.get(&m).into_iter().flatten() {
                    *syms.entry(name.as_str()).or_insert(0) += n;
                }
            }
            let dir = best(&dirs).unwrap_or_else(|| ".".to_string());
            let top_symbol = best(&syms);
            let base = match &top_symbol {
                Some(s) => format!("{dir}:{s}"),
                None => dir,
            };
            // clashes: first (smallest path) keeps the name, later get -2, -3
            let seen = taken.entry(base.clone()).or_insert(0);
            *seen += 1;
            let name = if *seen == 1 {
                base
            } else {
                format!("{base}-{seen}")
            };
            clusters.push(Cluster {
                name,
                files: members.iter().map(|&m| rels[m].to_string()).collect(),
                top_symbol,
            });
        }
        clusters.sort_by(|a, b| a.name.cmp(&b.name));
        clusters
    }
}
