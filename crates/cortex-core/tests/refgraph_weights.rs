// reference-weighted file graph: weight of A->B is the number of references
// in A that resolve to definitions in B. self references are excluded and
// files without edges still appear in `files`.
use std::collections::BTreeMap;

use cortex_core::index::Index;
use cortex_core::refgraph::file_graph;
use cortex_core::Engine;

#[test]
fn edge_weights_count_references_per_target_file() {
    let mut engine = Engine::new();
    // a calls helper (b) twice, util (c) once, and its own local (self edge)
    engine.open(
        "a.rs",
        "use crate::helper;\nuse crate::util;\n\
         fn local() -> i32 { 0 }\n\
         fn main() -> i32 { helper() + helper() + util() + local() }\n",
    );
    // b calls util (c) once
    engine.open(
        "b.rs",
        "use crate::util;\npub fn helper() -> i32 { util() }\n",
    );
    engine.open("c.rs", "pub fn util() -> i32 { 1 }\n");
    // d has no edges at all
    engine.open("d.rs", "fn lonely() -> i32 { 2 }\n");

    let res = Index::new(engine.graph()).resolve_all();
    let fg = file_graph(&engine, &res);

    assert_eq!(fg.files, vec!["a.rs", "b.rs", "c.rs", "d.rs"]);
    let expected: BTreeMap<(usize, usize), u32> =
        BTreeMap::from([((0, 1), 2), ((0, 2), 1), ((1, 2), 1)]);
    assert_eq!(fg.edges, expected);
}
