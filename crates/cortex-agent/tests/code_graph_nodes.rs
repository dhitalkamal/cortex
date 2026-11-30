// code_graph nodes and contains edges: one file node per source file, one
// symbol node per outline def with the id "<path>#<name>@<line>", the outline's
// kind label, the public flag, the container for methods; contains edges run
// file -> def and type -> method, evidence = the def's own location.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all, pos};

const SHAPES_TS: &str = "export class Shape {\n  area(): number {\n    return 1;\n  }\n}\nfunction hidden(): number {\n  return 2;\n}\nexport const LIMIT = 3;\n";

#[test]
fn file_node_per_open_file() {
    let agent = open_all(&[
        ("src/shapes.ts", SHAPES_TS),
        ("src/app.py", "def run():\n    pass\n"),
    ]);
    let g = build(&agent, None);
    let f = g.node("src/shapes.ts").expect("ts file node");
    assert_eq!(f["kind"], "file");
    assert_eq!(f["name"], "src/shapes.ts");
    assert_eq!(f["path"], "src/shapes.ts");
    assert_eq!(f["line"], 1);
    assert_eq!(f["public"], true);
    assert!(f.get("container").is_none(), "container omitted when None");
    assert!(g.node("src/app.py").is_some());
}

#[test]
fn symbol_nodes_match_outline_set_and_kinds() {
    let agent = open_all(&[
        ("src/shapes.ts", SHAPES_TS),
        (
            "src/app.py",
            "class A:\n    def m(self):\n        pass\n\ndef run():\n    pass\n",
        ),
    ]);
    let g = build(&agent, None);
    let outline = agent.outline();
    assert!(!outline.is_empty());
    for d in &outline {
        let id = format!("{}#{}@{}", d.location.path, d.name, d.location.line);
        let n = g.node(&id).unwrap_or_else(|| panic!("no node {id}"));
        assert_eq!(n["kind"], d.kind.as_str(), "{id}");
        assert_eq!(n["name"], d.name.as_str(), "{id}");
        assert_eq!(n["path"], d.location.path.as_str(), "{id}");
        assert_eq!(n["line"], d.location.line, "{id}");
        assert_eq!(n["public"], d.public, "{id}");
    }
    let symbols = g.node_json().iter().filter(|n| n["kind"] != "file").count();
    assert_eq!(symbols, outline.len(), "same def set as outline");
}

#[test]
fn public_flag_and_method_container() {
    let agent = open_all(&[("src/shapes.ts", SHAPES_TS)]);
    let g = build(&agent, None);
    assert_eq!(g.node("src/shapes.ts#hidden@6").unwrap()["public"], false);
    assert_eq!(g.node("src/shapes.ts#LIMIT@9").unwrap()["public"], true);
    let area = g.node("src/shapes.ts#area@2").expect("method node");
    assert_eq!(area["container"], "Shape");
    assert!(g
        .node("src/shapes.ts#Shape@1")
        .unwrap()
        .get("container")
        .is_none());
}

#[test]
fn rust_method_container_and_kinds() {
    let src = "pub struct Counter {\n    n: i32,\n}\n\nimpl Counter {\n    pub fn bump(&mut self) {\n        self.n += 1;\n    }\n}\n\nfn helper() {}\n";
    let agent = open_all(&[("src/counter.rs", src)]);
    let g = build(&agent, None);
    assert_eq!(
        g.node("src/counter.rs#Counter@1").unwrap()["kind"],
        "struct"
    );
    assert_eq!(
        g.node("src/counter.rs#bump@6").unwrap()["container"],
        "Counter"
    );
    assert_eq!(
        g.node("src/counter.rs#helper@11").unwrap()["kind"],
        "function"
    );
}

#[test]
fn contains_file_to_each_def() {
    let agent = open_all(&[("src/shapes.ts", SHAPES_TS)]);
    let g = build(&agent, None);
    for (id, needle) in [
        ("src/shapes.ts#Shape@1", "Shape"),
        ("src/shapes.ts#hidden@6", "hidden"),
        ("src/shapes.ts#LIMIT@9", "LIMIT"),
    ] {
        let (line, col) = pos(SHAPES_TS, needle, 0);
        g.expect(
            "src/shapes.ts",
            id,
            "contains",
            "exact",
            ("src/shapes.ts", line, col),
        );
    }
}

#[test]
fn contains_type_to_method_with_method_location_as_evidence() {
    let agent = open_all(&[("src/shapes.ts", SHAPES_TS)]);
    let g = build(&agent, None);
    let (line, col) = pos(SHAPES_TS, "area", 0);
    g.expect(
        "src/shapes.ts#Shape@1",
        "src/shapes.ts#area@2",
        "contains",
        "exact",
        ("src/shapes.ts", line, col),
    );
}

#[test]
fn contains_type_to_method_in_rust_and_python() {
    let rs = "struct Counter;\n\nimpl Counter {\n    fn bump(&self) {}\n}\n";
    let py = "class Store:\n    def save(self):\n        return 1\n";
    let agent = open_all(&[("src/c.rs", rs), ("src/s.py", py)]);
    let g = build(&agent, None);
    let (l, c) = pos(rs, "bump", 0);
    g.expect(
        "src/c.rs#Counter@1",
        "src/c.rs#bump@4",
        "contains",
        "exact",
        ("src/c.rs", l, c),
    );
    let (l, c) = pos(py, "save", 0);
    g.expect(
        "src/s.py#Store@1",
        "src/s.py#save@2",
        "contains",
        "exact",
        ("src/s.py", l, c),
    );
    g.expect(
        "src/s.py",
        "src/s.py#Store@1",
        "contains",
        "exact",
        ("src/s.py", 1, 7),
    );
}

#[test]
fn contains_edges_stay_inside_one_file() {
    let agent = open_all(&[
        ("src/a.ts", SHAPES_TS),
        ("src/b.ts", "export const Z = 1;\n"),
    ]);
    let g = build(&agent, None);
    for e in g.of_kind("contains") {
        assert_eq!(e.conf, "exact");
        assert!(
            e.to.starts_with(&e.path),
            "{e:?}: evidence is the def's own file"
        );
    }
    assert!(g.between("src/a.ts", "src/b.ts#Z@1", "contains").is_empty());
}
