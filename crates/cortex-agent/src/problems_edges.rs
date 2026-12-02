//! File edges made by import statements, with the first import line. The
//! resolver's dependency edges only see used names, so an import nobody
//! uses yet still counts here.

use std::collections::BTreeMap;

use cortex_core::index::Index;
use cortex_core::{Symbol, SymbolRole};

use crate::agent::Agent;
use cortex_core::FileId;

/// (importing file, imported file) -> smallest 1-based import line.
pub(crate) fn import_edges(agent: &Agent, index: &Index) -> BTreeMap<(FileId, FileId), usize> {
    let mut edges: BTreeMap<(FileId, FileId), usize> = BTreeMap::new();
    for imp in agent.engine.graph().imports() {
        // resolve the imported name as a use, the way the import counter does
        let as_use = Symbol {
            role: SymbolRole::Ref,
            module: None,
            scope: None,
            ..imp.clone()
        };
        let line = agent
            .engine
            .line_of(imp.file, imp.start_byte)
            .map_or(1, |(l, _, _)| l + 1);
        let mut targets: Vec<FileId> = index.resolve(&as_use).iter().map(|d| d.file).collect();
        targets.extend(index.import_files(&imp));
        for to in targets.into_iter().filter(|t| *t != imp.file) {
            let e = edges.entry((imp.file, to)).or_insert(line);
            *e = (*e).min(line);
        }
    }
    edges
}
