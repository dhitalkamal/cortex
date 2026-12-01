// code_graph ambiguity cap: a name-only member use with more than 3 candidate
// targets emits no possible edges and is recorded in `ambiguous` instead; uses
// with 1-3 candidates keep their possible edges; typed uses stay exact.
#[path = "common/graph.rs"]
mod graph;

use cortex_agent::{AmbiguousUse, CodeGraph, EdgeKind};
use graph::{graph as build, open_all, pos};

type Files = Vec<(String, String)>;

// n python classes in c1.py..cn.py, each defining `method`.
fn classes(n: usize, method: &str) -> Files {
    (1..=n)
        .map(|i| {
            (
                format!("c{i}.py"),
                format!("class C{i}:\n    def {method}(self):\n        return {i}\n"),
            )
        })
        .collect()
}

fn refs(files: &Files) -> Vec<(&str, &str)> {
    files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect()
}

fn code_graph(files: &Files) -> CodeGraph {
    open_all(&refs(files)).code_graph(None)
}

fn possible_calls_to(files: &Files, method: &str) -> usize {
    let g = build(&open_all(&refs(files)), None);
    g.of_kind("calls")
        .iter()
        .filter(|e| e.conf == "possible" && e.to.contains(&format!("#{method}@")))
        .count()
}

fn with_app(mut files: Files, app: &str) -> Files {
    files.push(("app.py".to_string(), app.to_string()));
    files
}

#[test]
fn three_candidates_keep_three_possible_edges_and_no_ambiguous_record() {
    let files = with_app(classes(3, "save"), "def run(thing):\n    thing.save()\n");
    assert_eq!(possible_calls_to(&files, "save"), 3);
    let cg = code_graph(&files);
    assert_eq!(cg.ambiguous, Vec::<AmbiguousUse>::new());
    assert_eq!(cg.counts().ambiguous_uses, 0);
}

#[test]
fn four_candidates_emit_no_possible_edges_and_one_ambiguous_record() {
    let app = "def run(thing):\n    thing.save()\n";
    let files = with_app(classes(4, "save"), app);
    assert_eq!(possible_calls_to(&files, "save"), 0);
    let (line, column) = pos(app, "save", 0);
    let cg = code_graph(&files);
    assert_eq!(
        cg.ambiguous,
        vec![AmbiguousUse {
            from: "app.py#run@1".to_string(),
            name: "save".to_string(),
            candidates: 4,
            path: "app.py".to_string(),
            line,
            column,
        }]
    );
    assert_eq!(cg.counts().ambiguous_uses, 1);
}

#[test]
fn each_use_is_judged_by_its_own_candidate_count() {
    // save has 4 candidates (ambiguous), load has 2 (kept as possible edges)
    let mut files = classes(4, "save");
    for i in 1..=2 {
        files.push((
            format!("d{i}.py"),
            format!("class D{i}:\n    def load(self):\n        return {i}\n"),
        ));
    }
    let files = with_app(
        files,
        "def run(thing):\n    thing.save()\n    thing.load()\n",
    );
    assert_eq!(possible_calls_to(&files, "save"), 0);
    assert_eq!(possible_calls_to(&files, "load"), 2);
    let cg = code_graph(&files);
    assert_eq!(cg.ambiguous.len(), 1);
    assert_eq!(cg.ambiguous[0].name, "save");
    assert_eq!(cg.ambiguous[0].candidates, 4);
}

#[test]
fn typed_ts_use_stays_exact_even_with_many_same_name_methods() {
    let mut files: Files = (1..=4)
        .map(|i| {
            (
                format!("src/o{i}.ts"),
                format!("export class O{i} {{\n  save(): number {{\n    return {i};\n  }}\n}}\n"),
            )
        })
        .collect();
    let store = "export class Store {\n  save(): number {\n    return 1;\n  }\n}\n";
    let app = "import { Store } from \"./store\";\nexport function run(s: Store) {\n  return s.save();\n}\n";
    files.push(("src/store.ts".to_string(), store.to_string()));
    files.push(("src/app.ts".to_string(), app.to_string()));
    let g = build(&open_all(&refs(&files)), None);
    let (l, c) = pos(app, "save", 0);
    g.expect(
        "src/app.ts#run@2",
        "src/store.ts#save@2",
        "calls",
        "exact",
        ("src/app.ts", l, c),
    );
    assert!(code_graph(&files).ambiguous.is_empty());
    // the 4 other candidates exceed the cap, so no possible edges either
    let possible = g
        .of_kind("calls")
        .iter()
        .filter(|e| e.conf == "possible" && e.from == "src/app.ts#run@2")
        .count();
    assert_eq!(possible, 0);
}

#[test]
fn typed_ts_use_keeps_possible_edges_within_the_cap_matching_find_usages() {
    let other = |i: usize| {
        (
            format!("src/o{i}.ts"),
            format!("export class O{i} {{\n  save(): number {{\n    return {i};\n  }}\n}}\n"),
        )
    };
    let store = "export class Store {\n  save(): number {\n    return 1;\n  }\n}\n";
    let app = "import { Store } from \"./store\";\nexport function run(s: Store) {\n  return s.save();\n}\n";
    let files: Files = vec![
        other(1),
        other(2),
        ("src/store.ts".to_string(), store.to_string()),
        ("src/app.ts".to_string(), app.to_string()),
    ];
    let agent = open_all(&refs(&files));
    let g = build(&agent, None);
    let (l, c) = pos(app, "save", 0);
    g.expect(
        "src/app.ts#run@2",
        "src/store.ts#save@2",
        "calls",
        "exact",
        ("src/app.ts", l, c),
    );
    let calls = g.of_kind("calls");
    let from_run: Vec<_> = calls
        .iter()
        .filter(|e| e.from == "src/app.ts#run@2")
        .collect();
    assert_eq!(from_run.iter().filter(|e| e.conf == "exact").count(), 1);
    let mut possible: Vec<(String, String, usize, usize)> = from_run
        .iter()
        .filter(|e| e.conf == "possible")
        .map(|e| (e.to.clone(), e.path.clone(), e.line, e.col))
        .collect();
    possible.sort();
    let mut maybe = Vec::new();
    for i in 1..=2 {
        let path = format!("src/o{i}.ts");
        let id = agent.id_of(&path).unwrap();
        let byte = agent.locate(id, "save").unwrap();
        for u in agent.find_usages(id, byte) {
            if u.kind == Some("maybe") {
                maybe.push((format!("{path}#save@2"), u.path, u.line, u.column));
            }
        }
    }
    maybe.sort();
    assert_eq!(maybe.len(), 2);
    assert_eq!(possible, maybe);
    assert!(code_graph(&files).ambiguous.is_empty());
}

const APP: &str = "def run(t):\n    t.save(); t.save()\n    t.load()\n";

// five-candidate uses in a.py, app.py (two on one line, then a later line) and
// z.py; file paths sort differently than the order they are added
fn many_uses() -> Files {
    let mut files = classes(5, "save");
    files.extend(
        classes(5, "load")
            .into_iter()
            .map(|(p, t)| (format!("l{p}"), t)),
    );
    files.push((
        "z.py".to_string(),
        "def zed(t):\n    t.save()\n".to_string(),
    ));
    files.push((
        "a.py".to_string(),
        "def aaa(t):\n    t.save()\n".to_string(),
    ));
    files.push(("app.py".to_string(), APP.to_string()));
    files
}

#[test]
fn ambiguous_records_carry_the_use_site_and_are_sorted() {
    let cg = code_graph(&many_uses());
    let (l1, c1) = pos(APP, "save", 0);
    let (_, c2) = pos(APP, "save", 1);
    let (l3, c3) = pos(APP, "load", 0);
    let rec = |from: &str, name: &str, path: &str, line, column| AmbiguousUse {
        from: from.to_string(),
        name: name.to_string(),
        candidates: 5,
        path: path.to_string(),
        line,
        column,
    };
    assert_eq!(
        cg.ambiguous,
        vec![
            rec("a.py#aaa@1", "save", "a.py", 2, 7),
            rec("app.py#run@1", "save", "app.py", l1, c1),
            rec("app.py#run@1", "save", "app.py", l1, c2),
            rec("app.py#run@1", "load", "app.py", l3, c3),
            rec("z.py#zed@1", "save", "z.py", 2, 7),
        ]
    );
    assert_eq!(cg.counts().ambiguous_uses, 5);
}

#[test]
fn ambiguous_serializes_under_its_own_key_and_counts_key() {
    let cg = code_graph(&many_uses());
    let v = serde_json::to_value(&cg).unwrap();
    assert_eq!(v["ambiguous"].as_array().unwrap().len(), 5);
    let first = &v["ambiguous"][0];
    for key in ["from", "name", "candidates", "path", "line", "column"] {
        assert!(first.get(key).is_some(), "missing {key}: {first}");
    }
    let counts = serde_json::to_value(cg.counts()).unwrap();
    assert_eq!(counts["ambiguous_uses"], 5);
}

#[test]
fn two_builds_serialize_to_identical_bytes_including_ambiguous() {
    let files = many_uses();
    let first = code_graph(&files);
    assert_eq!(first.ambiguous.len(), 5);
    let a = serde_json::to_vec(&first).unwrap();
    let b = serde_json::to_vec(&code_graph(&files)).unwrap();
    assert_eq!(a, b);
}

#[test]
fn filtered_keeps_ambiguous_whatever_the_filters_say() {
    let g = code_graph(&many_uses());
    assert_eq!(g.ambiguous.len(), 5);
    assert_eq!(g.filtered(true, None).ambiguous, g.ambiguous);
    assert_eq!(g.filtered(false, None).ambiguous, g.ambiguous);
    assert_eq!(g.filtered(false, Some(&[])).ambiguous, g.ambiguous);
    assert_eq!(
        g.filtered(true, Some(&[EdgeKind::Imports])).ambiguous,
        g.ambiguous
    );
}
