//! Reference-weighted file graph: edge A -> B counts the references in A
//! that resolve to definitions in B.

use std::collections::BTreeMap;

use crate::engine::Engine;
use crate::index::Resolution;
use crate::types::FileId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileGraph {
    /// open file paths, sorted; edge indices point into this list
    pub files: Vec<String>,
    /// (from, to) -> number of references; self edges are never present
    pub edges: BTreeMap<(usize, usize), u32>,
}

pub fn file_graph(engine: &Engine, res: &Resolution) -> FileGraph {
    // sort by path so indices do not depend on hash or open order
    let mut named: Vec<(String, FileId)> = engine
        .open_files()
        .into_iter()
        .filter_map(|id| engine.path_of(id).map(|p| (p, id)))
        .collect();
    named.sort();
    let index_of: BTreeMap<FileId, usize> = named
        .iter()
        .enumerate()
        .map(|(i, (_, id))| (*id, i))
        .collect();

    let mut edges: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for def in engine.graph().definitions() {
        let Some(&to) = index_of.get(&def.file) else {
            continue;
        };
        for r in res.usages_of(&def) {
            if r.file == def.file {
                continue;
            }
            if let Some(&from) = index_of.get(&r.file) {
                *edges.entry((from, to)).or_insert(0) += 1;
            }
        }
    }
    FileGraph {
        files: named.into_iter().map(|(p, _)| p).collect(),
        edges,
    }
}
