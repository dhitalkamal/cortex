//! TS/JS namespace imports: `import * as ns from "./m"` hands the importer
//! the whole module, and `ns[name]` cannot be resolved statically, so every
//! export of `m` counts as used while the importing file is alive.

use std::collections::BTreeSet;

use cortex_core::index::Index;
use cortex_core::FileId;

use crate::agent::Agent;
use crate::dead_code_facts::{tongue_of, Tongue};

/// (importing file, imported file) for every `import * as ns from` of a
/// TS/JS file whose module resolves to a loaded file.
pub(crate) fn namespace_imports(agent: &Agent, index: &Index) -> BTreeSet<(FileId, FileId)> {
    let mut out = BTreeSet::new();
    for imp in agent.engine.graph().imports() {
        let ts_js = agent
            .engine
            .path_of(imp.file)
            .is_some_and(|p| tongue_of(&p) == Some(Tongue::Script));
        if ts_js && is_namespace_import(imp.start_byte, &agent.source(imp.file)) {
            out.extend(index.import_files(&imp).into_iter().map(|f| (imp.file, f)));
        }
    }
    out
}

// the bound name of `* as ns` follows `*` and `as`
fn is_namespace_import(start: usize, src: &str) -> bool {
    src.get(..start)
        .and_then(|s| s.trim_end().strip_suffix("as"))
        .is_some_and(|s| s.trim_end().ends_with('*'))
}

/// Files whose exports are all reachable through a namespace import of a
/// file that is itself alive.
pub(crate) fn namespace_live_files(
    agent: &Agent,
    index: &Index,
    dead_files: &BTreeSet<FileId>,
) -> BTreeSet<FileId> {
    namespace_imports(agent, index)
        .into_iter()
        .filter(|(importer, _)| !dead_files.contains(importer))
        .map(|(_, module)| module)
        .collect()
}
