// code_graph agrees with find_usages on a small multi-file ts project: per def,
// exact calls+references evidence == untagged usages, possible == "maybe",
// imports == "import". every edge endpoint is a node.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all};
use std::collections::BTreeSet;

type Loc = (String, usize, usize);

const FILES: [(&str, &str); 4] = [
    ("src/lib.ts", "export const LIMIT = 20;\nexport function helper(n: number): number {\n  return n + LIMIT;\n}\nexport class Store {\n  save(): number {\n    return helper(1);\n  }\n}\n"),
    ("src/app.ts", "import { helper, LIMIT, Store } from \"./lib\";\nexport function run(thing: any): number {\n  const s = new Store();\n  thing.save();\n  return helper(LIMIT) + s.save();\n}\n"),
    ("src/more.ts", "import { helper } from \"./lib\";\nexport const v = helper(3);\nexport function again(): number {\n  return helper(4);\n}\n"),
    ("src/index.ts", "export { helper } from \"./lib\";\nimport(\"./more\");\n"),
];

#[test]
fn per_def_edges_equal_find_usages_partitions() {
    let agent = open_all(&FILES);
    let g = build(&agent, None);
    let edges = g.edges();
    let mut checked = 0;
    for d in agent.outline() {
        let id = format!("{}#{}@{}", d.location.path, d.name, d.location.line);
        let file = agent.id_of(&d.location.path).unwrap();
        let byte = agent.locate(file, &d.name).unwrap();
        let hits = agent.find_usages(file, byte);
        let pick = |want: Option<&str>| -> BTreeSet<Loc> {
            hits.iter()
                .filter(|l| l.kind == want)
                .map(|l| (l.path.clone(), l.line, l.column))
                .collect()
        };
        let into = |kinds: &[&str], conf: &str| -> BTreeSet<Loc> {
            edges
                .iter()
                .filter(|e| e.to == id && kinds.contains(&e.kind.as_str()) && e.conf == conf)
                .map(|e| (e.path.clone(), e.line, e.col))
                .collect()
        };
        assert_eq!(
            into(&["calls", "references"], "exact"),
            pick(None),
            "exact {id}"
        );
        assert_eq!(
            into(&["calls", "references"], "possible"),
            pick(Some("maybe")),
            "possible {id}"
        );
        assert_eq!(
            into(&["imports"], "exact"),
            pick(Some("import")),
            "imports {id}"
        );
        checked += 1;
    }
    assert!(checked >= 6, "fixture should define several defs");
}

#[test]
fn every_edge_endpoint_is_a_node() {
    let agent = open_all(&FILES);
    let g = build(&agent, None);
    let ids: BTreeSet<String> = g.ids().into_iter().collect();
    assert!(!g.edges().is_empty());
    for e in g.edges() {
        assert!(ids.contains(&e.from), "dangling from: {e:?}");
        assert!(ids.contains(&e.to), "dangling to: {e:?}");
    }
}

#[test]
fn file_level_dependents_match_dependencies_for_exact_edges() {
    let agent = open_all(&FILES);
    let g = build(&agent, None);
    let file_of = |id: &str| id.split('#').next().unwrap().to_string();
    for (path, _) in FILES {
        let by: BTreeSet<String> = agent
            .dependencies(agent.id_of(path).unwrap())
            .depended_by
            .into_iter()
            .collect();
        let from_edges: BTreeSet<String> = g
            .edges()
            .into_iter()
            .filter(|e| e.kind != "contains" && e.conf == "exact" && file_of(&e.to) == path)
            .map(|e| file_of(&e.from))
            .filter(|f| f != path)
            .collect();
        assert_eq!(from_edges, by, "dependents of {path}");
    }
}
