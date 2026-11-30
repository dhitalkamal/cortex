// code_graph confidence: exact when the engine resolved the target; possible
// for a name-only member match on an unknown receiver (find_usages "maybe").
// possible edges are kept, never promoted.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all, pos};

#[test]
fn python_unknown_receiver_member_call_is_possible() {
    let store = "class Store:\n    def save(self):\n        return 1\n";
    let app = "def run(thing):\n    thing.save()\n";
    let agent = open_all(&[("store.py", store), ("app.py", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "save", 0);
    g.expect(
        "app.py#run@1",
        "store.py#save@2",
        "calls",
        "possible",
        ("app.py", l, c),
    );
    assert!(g
        .between("app.py#run@1", "store.py#save@2", "calls")
        .iter()
        .all(|e| e.conf == "possible"));
}

#[test]
fn ts_unknown_receiver_member_call_is_possible() {
    let store = "export class Store {\n  save(): number {\n    return 1;\n  }\n}\n";
    let app = "export function run(thing: any) {\n  return thing.save();\n}\n";
    let agent = open_all(&[("src/store.ts", store), ("src/app.ts", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "save", 0);
    g.expect(
        "src/app.ts#run@1",
        "src/store.ts#save@2",
        "calls",
        "possible",
        ("src/app.ts", l, c),
    );
}

#[test]
fn ts_known_receiver_member_call_is_exact_not_possible() {
    let store = "export class Store {\n  save(): number {\n    return 1;\n  }\n}\n";
    let app = "import { Store } from \"./store\";\nexport function run(s: Store) {\n  return s.save();\n}\n";
    let agent = open_all(&[("src/store.ts", store), ("src/app.ts", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "save", 0);
    g.expect(
        "src/app.ts#run@2",
        "src/store.ts#save@2",
        "calls",
        "exact",
        ("src/app.ts", l, c),
    );
    assert!(
        g.between("src/app.ts#run@2", "src/store.ts#save@2", "calls")
            .iter()
            .all(|e| e.conf == "exact"),
        "a resolved call must not also appear as possible"
    );
}

// today the engine does not infer a receiver type from `new X()`; find_usages
// reports "maybe" there, so the graph must agree. Flip when inference lands.
#[test]
fn ts_new_expression_receiver_is_possible_today() {
    let store = "export class Store {\n  save(): number {\n    return 1;\n  }\n}\n";
    let app = "import { Store } from \"./store\";\nexport function run() {\n  const s = new Store();\n  return s.save();\n}\n";
    let agent = open_all(&[("src/store.ts", store), ("src/app.ts", app)]);
    let g = build(&agent, None);
    let (l, c) = pos(app, "save", 0);
    g.expect(
        "src/app.ts#run@2",
        "src/store.ts#save@2",
        "calls",
        "possible",
        ("src/app.ts", l, c),
    );
}

#[test]
fn possible_edges_match_find_usages_maybe_lines() {
    let store = "class Store:\n    def save(self):\n        return 1\n";
    let app = "def run(thing):\n    thing.save()\n\ndef run2(other):\n    other.save()\n";
    let agent = open_all(&[("store.py", store), ("app.py", app)]);
    let g = build(&agent, None);
    let store_id = agent.id_of("store.py").unwrap();
    let byte = agent.locate(store_id, "save").unwrap();
    let mut maybe: Vec<(String, usize, usize)> = agent
        .find_usages(store_id, byte)
        .into_iter()
        .filter(|l| l.kind == Some("maybe"))
        .map(|l| (l.path, l.line, l.column))
        .collect();
    maybe.sort();
    let mut possible: Vec<(String, usize, usize)> = g
        .edges()
        .into_iter()
        .filter(|e| e.to == "store.py#save@2" && e.conf == "possible")
        .map(|e| (e.path, e.line, e.col))
        .collect();
    possible.sort();
    assert_eq!(maybe.len(), 2);
    assert_eq!(possible, maybe);
}
