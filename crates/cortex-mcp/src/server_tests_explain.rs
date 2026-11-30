// tests for the explain tool: compact card text, json equal to the agent's
// Explanation, errors, and the tool listing.
use super::*;
use cortex_agent::{Agent, NodeRef, TraversalOpts};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";
const TARGET: &str = "export function target() {}\n";
const A_TS: &str = "import { target } from \"./lib\";\nexport function zed() {\n  target();\n}\nexport function alpha() {\n  target();\n}\n";
const B_TS: &str = "import { target } from \"./lib\";\nexport function beta() {\n  target();\n}\n";
const HERITAGE: &str = "export class Base {}\nexport class Sub extends Base {}\n";
const FANOUT: &str = "export function f1() {}\nexport function f2() {}\nexport function f3() {}\nexport function f4() {}\nexport function top() {\n  f1();\n  f2();\n  f3();\n  f4();\n}\n";

fn server(files: &[(&str, &str)]) -> Server {
    let mut server = Server::new();
    for (path, text) in files {
        server
            .dispatch("open_file", &json!({ "path": path, "text": text }))
            .unwrap();
    }
    server
}

fn lines(out: &str) -> Vec<&str> {
    out.lines().collect()
}

#[test]
fn compact_card_is_plain_lines_with_the_pinned_sections() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch("explain", &json!({ "path": "src/chain.ts", "symbol": "b" }))
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "src/chain.ts#b@2 (function, public)",
            "export function b() {",
            "used by (1, exact)",
            "  src/chain.ts (1): a",
            "uses (1)",
            "  src/chain.ts#c@1 (function) <- src/chain.ts:3:3 calls",
            "confidence: in 1 exact / 0 possible, out 1 exact / 0 possible",
        ]
    );
}

#[test]
fn id_argument_gives_the_same_card() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let by_sym = s
        .dispatch("explain", &json!({ "path": "src/chain.ts", "symbol": "b" }))
        .unwrap();
    let by_id = s
        .dispatch("explain", &json!({ "id": "src/chain.ts#b@2" }))
        .unwrap();
    assert_eq!(by_sym, by_id);
}

#[test]
fn callers_are_one_line_per_file_and_imports_are_listed() {
    let mut s = server(&[
        ("src/lib.ts", TARGET),
        ("src/a.ts", A_TS),
        ("src/b.ts", B_TS),
    ]);
    let out = s
        .dispatch("explain", &json!({ "id": "src/lib.ts#target@1" }))
        .unwrap();
    let got = lines(&out);
    assert!(got.contains(&"used by (3, exact)"), "{out}");
    assert!(got.contains(&"  src/a.ts (2): alpha, zed"), "{out}");
    assert!(got.contains(&"  src/b.ts (1): beta"), "{out}");
    assert!(got.contains(&"imported by (2)"), "{out}");
    assert!(
        got.contains(&"  src/a.ts (file) <- src/a.ts:1:10 imports"),
        "{out}"
    );
}

#[test]
fn inheritance_sections_appear_only_when_non_empty() {
    let mut s = server(&[("src/h.ts", HERITAGE)]);
    let sub = s
        .dispatch("explain", &json!({ "id": "src/h.ts#Sub@2" }))
        .unwrap();
    assert!(sub.lines().any(|l| l == "inherits (1)"), "{sub}");
    assert!(
        sub.lines()
            .any(|l| l == "  src/h.ts#Base@1 (class) <- src/h.ts:2:26 inherits"),
        "{sub}"
    );
    assert!(!sub.contains("inherited by"), "{sub}");
    let base = s
        .dispatch("explain", &json!({ "id": "src/h.ts#Base@1" }))
        .unwrap();
    assert!(base.lines().any(|l| l == "inherited by (1)"), "{base}");
    assert!(!base.lines().any(|l| l.starts_with("inherits (")), "{base}");
}

#[test]
fn a_def_with_no_relations_prints_only_the_header_signature_and_confidence() {
    let mut s = server(&[("src/lib.ts", TARGET)]);
    let out = s
        .dispatch("explain", &json!({ "id": "src/lib.ts#target@1" }))
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "src/lib.ts#target@1 (function, public)",
            "export function target() {}",
            "confidence: in 0 exact / 0 possible, out 0 exact / 0 possible",
        ]
    );
}

#[test]
fn omitted_entries_end_with_a_count_line() {
    let mut s = server(&[("src/fan.ts", FANOUT)]);
    let out = s
        .dispatch(
            "explain",
            &json!({ "path": "src/fan.ts", "symbol": "top", "max_nodes": 2 }),
        )
        .unwrap();
    assert_eq!(lines(&out).last(), Some(&"(2 more not shown)"));
    assert_eq!(
        out.lines().filter(|l| l.contains(" <- ")).count(),
        2,
        "{out}"
    );
}

#[test]
fn hidden_possible_edges_end_with_a_hint_line() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch("explain", &json!({ "id": "src/app.ts#go@2" }))
        .unwrap();
    assert_eq!(
        lines(&out).last(),
        Some(&"(1 possible hidden; pass include_possible=true)")
    );
    assert!(out.contains("out 1 exact / 1 possible"), "{out}");
    assert!(!out.contains("src/lib.ts#run@2"), "{out}");
}

#[test]
fn included_possible_edges_are_labelled_and_leave_no_hint() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "explain",
            &json!({ "id": "src/app.ts#go@2", "include_possible": true }),
        )
        .unwrap();
    assert!(
        out.lines()
            .any(|l| l == "  src/lib.ts#run@2 (method) <- src/app.ts:3:5 calls possible"),
        "{out}"
    );
    assert!(!out.contains("pass include_possible"), "{out}");
}

#[test]
fn json_format_equals_the_agents_explanation() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "explain",
            &json!({ "path": "src/app.ts", "symbol": "go", "include_possible": true, "format": "json" }),
        )
        .unwrap();
    let got: Value = serde_json::from_str(&out).expect(&out);
    let mut agent = Agent::new();
    agent.open("src/lib.ts", LIB);
    agent.open("src/app.ts", APP);
    let target = NodeRef::At {
        path: "src/app.ts".into(),
        symbol: Some("go".into()),
        line: None,
    };
    let opts = TraversalOpts {
        include_possible: true,
        ..Default::default()
    };
    let want = serde_json::to_value(agent.explain(None, &target, &opts).unwrap()).unwrap();
    assert_eq!(got, want);
}

#[test]
fn unknown_symbol_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let err = s
        .dispatch(
            "explain",
            &json!({ "path": "src/chain.ts", "symbol": "nope" }),
        )
        .unwrap_err();
    assert!(!err.is_empty());
}

#[test]
fn missing_path_and_id_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    assert!(s.dispatch("explain", &json!({})).is_err());
    assert!(s.dispatch("explain", &json!({ "symbol": "a" })).is_err());
}

#[test]
fn explain_is_listed_with_its_arguments() {
    let list = crate::schema::tool_schemas();
    let t = list
        .iter()
        .find(|t| t["name"] == "explain")
        .expect("explain tool");
    let props = &t["inputSchema"]["properties"];
    for arg in [
        "path",
        "symbol",
        "line",
        "id",
        "include_possible",
        "max_nodes",
        "format",
    ] {
        assert!(props[arg].is_object(), "{arg}");
    }
}

#[test]
fn explain_is_annotated_read_only() {
    let hints = crate::tool_hints::hints("explain");
    assert_eq!(hints["readOnlyHint"], true);
    assert_eq!(hints["destructiveHint"], false);
}
