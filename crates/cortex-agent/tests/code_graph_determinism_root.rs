// code_graph determinism (byte-identical json across separately loaded agents,
// nodes sorted by id, edges sorted by (from, to, kind, path, line, column,
// confidence), no duplicates) and the root filter (only files under the prefix,
// only edges with both ends inside).
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all};

const FILES: [(&str, &str); 4] = [
    ("src/lib.ts", "export function helper(n: number): number {\n  return n + 1;\n}\nexport class Box {\n  open(): number {\n    return helper(1);\n  }\n}\n"),
    ("src/app.ts", "import { helper, Box } from \"./lib\";\nexport function run(x: any) {\n  x.open();\n  return helper(2) + new Box().open();\n}\n"),
    ("tools/py/a.py", "class A:\n    def go(self):\n        return 1\n"),
    ("tools/py/b.py", "from a import A\n\ndef use(t):\n    A().go()\n    t.go()\n"),
];

#[test]
fn two_loads_serialize_byte_identically() {
    let one = serde_json::to_string(&build(&open_all(&FILES), None).json).unwrap();
    let two = serde_json::to_string(&build(&open_all(&FILES), None).json).unwrap();
    assert_eq!(one, two);
    assert!(one.contains("\"edges\""), "{one}");
}

#[test]
fn nodes_are_sorted_by_id() {
    let g = build(&open_all(&FILES), None);
    let ids = g.ids();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
}

#[test]
fn edges_are_sorted_and_unique() {
    let g = build(&open_all(&FILES), None);
    let key = |e: &graph::E| {
        (
            e.from.clone(),
            e.to.clone(),
            e.kind.clone(),
            e.path.clone(),
            e.line,
            e.col,
            e.conf.clone(),
        )
    };
    let edges = g.edges();
    assert!(edges.len() > 5);
    let keys: Vec<_> = edges.iter().map(key).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "edge order");
    sorted.dedup();
    assert_eq!(
        keys.len(),
        sorted.len(),
        "one edge per (from,to,kind,path,line,col,conf)"
    );
}

#[test]
fn root_keeps_only_files_under_the_prefix() {
    let g = build(&open_all(&FILES), Some("src/"));
    let ids = g.ids();
    assert!(ids.iter().any(|i| i.ends_with("lib.ts")));
    assert!(
        ids.iter()
            .all(|i| !i.contains("tools/") && !i.contains("a.py") && !i.contains("b.py")),
        "{ids:?}"
    );
    for e in g.edges() {
        assert!(
            ids.contains(&e.from) && ids.contains(&e.to),
            "edge leaves the root: {e:?}"
        );
    }
    assert!(!g.edges().is_empty());
}

#[test]
fn root_drops_edges_that_cross_out_of_it() {
    // app.ts imports and calls lib.ts; with only the app side in scope both
    // endpoints are not inside, so the edges vanish
    let files = [FILES[0], FILES[1]];
    let agent = open_all(&[
        ("src/lib/lib.ts", files[0].1),
        (
            "src/app/app.ts",
            "import { helper } from \"../lib/lib\";\nexport const v = helper(1);\n",
        ),
    ]);
    let g = build(&agent, Some("src/app/"));
    assert!(
        g.ids().iter().all(|i| i.starts_with("app.ts")),
        "{:?}",
        g.ids()
    );
    assert!(g
        .edges()
        .iter()
        .all(|e| e.to.starts_with("app.ts") && e.from.starts_with("app.ts")));
    assert!(g.node("app.ts").is_some() && g.node("app.ts#v@2").is_some());
    assert!(g.of_kind("imports").is_empty() && g.of_kind("calls").is_empty());
}

#[test]
fn no_root_means_every_open_file() {
    let g = build(&open_all(&FILES), None);
    for (path, _) in FILES {
        assert!(g.node(path).is_some(), "{path}");
    }
}
