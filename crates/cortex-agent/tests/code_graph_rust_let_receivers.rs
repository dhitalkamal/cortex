// code_graph: a rust receiver bound by `let x = T::new()` gives an exact call
// edge to T's method, and no possible edge to a same-named method on another
// type.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all, pos};

const SRC: &str = "\
pub struct Alpha;
pub struct Beta;
impl Alpha {
    pub fn new() -> Self { Alpha }
    pub fn go(&self) {}
}
impl Beta {
    pub fn go(&self) {}
}
pub fn run() {
    let x = Alpha::new();
    x.go();
}
";

#[test]
fn let_initialized_receiver_call_edge_is_exact() {
    let agent = open_all(&[("src/lib.rs", SRC)]);
    let g = build(&agent, None);
    let (l, c) = pos(SRC, "go();\n}", 0);
    let calls: Vec<_> = g
        .edges()
        .into_iter()
        .filter(|e| e.kind == "calls" && e.line == l && e.col == c)
        .map(|e| (e.from, e.to, e.conf))
        .collect();
    assert_eq!(
        calls,
        vec![(
            "src/lib.rs#run@10".to_string(),
            "src/lib.rs#go@5".to_string(),
            "exact".to_string()
        )]
    );
}
