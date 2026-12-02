// code_graph calls edges: enclosing def (or the file node for top-level code)
// -> callee def, evidence = the call site's line and column; recursion is a
// real edge; the definition site itself never makes a self-loop.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all, pos};

const LIB_TS: &str = "export function helper(n: number): number {\n  return n + 1;\n}\n";

#[test]
fn ts_call_from_enclosing_function_at_the_call_site() {
    let app = "import { helper } from \"./lib\";\nexport function run(): number {\n  return helper(2);\n}\n";
    let agent = open_all(&[("src/lib.ts", LIB_TS), ("src/app.ts", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "helper", 1);
    g.expect(
        "src/app.ts#run@2",
        "src/lib.ts#helper@1",
        "calls",
        "exact",
        ("src/app.ts", l, c),
    );
    assert_eq!(
        g.between("src/app.ts#run@2", "src/lib.ts#helper@1", "calls")
            .len(),
        1
    );
}

#[test]
fn ts_top_level_call_comes_from_the_file_node() {
    let app = "import { helper } from \"./lib\";\nconst v = helper(1);\n";
    let agent = open_all(&[("src/lib.ts", LIB_TS), ("src/app.ts", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "helper", 1);
    g.expect(
        "src/app.ts",
        "src/lib.ts#helper@1",
        "calls",
        "exact",
        ("src/app.ts", l, c),
    );
}

#[test]
fn ts_method_resolved_by_receiver_type_is_exact() {
    let src = "export class Box {\n  open(): number {\n    return 1;\n  }\n}\nexport function use(b: Box): number {\n  return b.open();\n}\n";
    let agent = open_all(&[("src/box.ts", src)]);
    let g = build(&agent, None);
    let (l, c) = pos(src, "open", 1);
    g.expect(
        "src/box.ts#use@6",
        "src/box.ts#open@2",
        "calls",
        "exact",
        ("src/box.ts", l, c),
    );
}

#[test]
fn recursion_is_a_calls_edge_but_the_definition_is_not() {
    let src =
        "export function fact(n: number): number {\n  return n <= 1 ? 1 : n * fact(n - 1);\n}\n";
    let agent = open_all(&[("src/f.ts", src)]);
    let g = build(&agent, None);
    let id = "src/f.ts#fact@1";
    let (l, c) = pos(src, "fact", 1);
    let edges = g.between(id, id, "calls");
    assert_eq!(
        edges.len(),
        1,
        "only the recursive call, not the def name: {edges:?}"
    );
    assert_eq!((edges[0].line, edges[0].col), (l, c));
    assert!(g.between(id, id, "references").is_empty());
}

#[test]
fn rust_cross_file_and_recursive_calls() {
    let a = "pub fn leaf() -> i32 { 1 }\n";
    let b = "use crate::a::leaf;\n\npub fn walk(n: i32) -> i32 {\n    if n == 0 { leaf() } else { walk(n - 1) }\n}\n";
    let agent = open_all(&[("src/a.rs", a), ("src/b.rs", b)]);
    let g = build(&agent, None);
    let (l, c) = pos(b, "leaf", 1);
    g.expect(
        "src/b.rs#walk@3",
        "src/a.rs#leaf@1",
        "calls",
        "exact",
        ("src/b.rs", l, c),
    );
    let (l, c) = pos(b, "walk", 1);
    g.expect(
        "src/b.rs#walk@3",
        "src/b.rs#walk@3",
        "calls",
        "exact",
        ("src/b.rs", l, c),
    );
    assert_eq!(
        g.between("src/b.rs#walk@3", "src/b.rs#walk@3", "calls")
            .len(),
        1
    );
}

#[test]
fn rust_method_call_through_typed_receiver() {
    let src = "struct Counter { n: i32 }\n\nimpl Counter {\n    fn bump(&mut self) { self.n += 1; }\n    fn twice(&mut self) {\n        self.bump();\n        self.bump();\n    }\n}\n";
    let agent = open_all(&[("src/c.rs", src)]);
    let g = build(&agent, None);
    let edges = g.between("src/c.rs#twice@5", "src/c.rs#bump@4", "calls");
    let lines: Vec<_> = edges.iter().map(|e| (e.line, e.conf.as_str())).collect();
    assert_eq!(lines, vec![(6, "exact"), (7, "exact")], "{edges:?}");
}

#[test]
fn python_cross_file_call_from_function() {
    let lib = "def helper(n):\n    return n + 1\n";
    let app = "from lib import helper\n\ndef run():\n    return helper(2)\n";
    let agent = open_all(&[("lib.py", lib), ("app.py", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "helper", 1);
    g.expect(
        "app.py#run@3",
        "lib.py#helper@1",
        "calls",
        "exact",
        ("app.py", l, c),
    );
}

#[test]
fn python_self_method_call_is_exact() {
    let src = "class Svc:\n    def inner(self):\n        return 1\n\n    def outer(self):\n        return self.inner()\n";
    let agent = open_all(&[("svc.py", src)]);
    let g = build(&agent, None);
    let (l, c) = pos(src, "inner", 1);
    g.expect(
        "svc.py#outer@5",
        "svc.py#inner@2",
        "calls",
        "exact",
        ("svc.py", l, c),
    );
}

#[test]
fn go_same_package_call_and_recursion() {
    let src = "package main\n\nfunc leaf() int { return 1 }\n\nfunc walk(n int) int {\n\tif n == 0 {\n\t\treturn leaf()\n\t}\n\treturn walk(n - 1)\n}\n";
    let agent = open_all(&[("main.go", src)]);
    let g = build(&agent, None);
    let (l, c) = pos(src, "leaf", 1);
    g.expect(
        "main.go#walk@5",
        "main.go#leaf@3",
        "calls",
        "exact",
        ("main.go", l, c),
    );
    let (l, c) = pos(src, "walk", 1);
    g.expect(
        "main.go#walk@5",
        "main.go#walk@5",
        "calls",
        "exact",
        ("main.go", l, c),
    );
}
