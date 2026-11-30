// tests for the affected tool: compact text, trailer lines, json equal to the
// agent's Affected, errors, and the tool listing.
use super::*;
use cortex_agent::{Agent, NodeRef, TraversalOpts};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";
const OUTER: &str = "import { go } from \"./app\";\nexport function outer() {\n  go(1);\n}\n";
const AMB: &str = "export function dup() {}\nexport class A {\n  dup() {}\n}\nexport function user() {\n  dup();\n}\n";
const FAN: &str = "export function leaf() {}\nexport function c1() {\n  leaf();\n}\nexport function c2() {\n  leaf();\n}\nexport function c3() {\n  leaf();\n}\nexport function d1() {\n  c1();\n}\nexport function e1() {\n  d1();\n}\n";

fn server(files: &[(&str, &str)]) -> Server {
    let mut server = Server::new();
    for (path, text) in files {
        server
            .dispatch("open_file", &json!({ "path": path, "text": text }))
            .unwrap();
    }
    server
}

fn possible_server() -> Server {
    server(&[
        ("src/lib.ts", LIB),
        ("src/app.ts", APP),
        ("src/outer.ts", OUTER),
    ])
}

fn lines(out: &str) -> Vec<&str> {
    out.lines().collect()
}

#[test]
fn compact_output_is_a_header_then_each_file_with_its_nodes() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch(
            "affected",
            &json!({ "path": "src/chain.ts", "symbol": "c" }),
        )
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "affected by src/chain.ts#c@1: 2 nodes in 1 files (exact edges only)",
            "src/chain.ts",
            "  b (function) depth 1 <- calls at src/chain.ts:3:3",
            "  a (function) depth 2 <- calls at src/chain.ts:6:3",
        ]
    );
}

#[test]
fn id_argument_gives_the_same_output() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let by_sym = s
        .dispatch(
            "affected",
            &json!({ "path": "src/chain.ts", "symbol": "c" }),
        )
        .unwrap();
    let by_id = s
        .dispatch("affected", &json!({ "id": "src/chain.ts#c@1" }))
        .unwrap();
    assert_eq!(by_sym, by_id);
}

#[test]
fn a_target_with_no_dependents_is_just_the_header() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch("affected", &json!({ "id": "src/chain.ts#a@5" }))
        .unwrap();
    assert_eq!(
        lines(&out),
        vec!["affected by src/chain.ts#a@5: 0 nodes in 0 files (exact edges only)"]
    );
}

#[test]
fn a_line_picks_among_same_named_defs() {
    let mut s = server(&[("src/amb.ts", AMB)]);
    let out = s
        .dispatch(
            "affected",
            &json!({ "path": "src/amb.ts", "symbol": "dup", "line": 1 }),
        )
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "affected by src/amb.ts#dup@1: 1 nodes in 1 files (exact edges only)",
            "src/amb.ts",
            "  user (function) depth 1 <- calls at src/amb.ts:6:3",
        ]
    );
}

#[test]
fn a_cap_adds_a_not_shown_trailer() {
    let mut s = server(&[("src/caps.ts", FAN)]);
    let out = s
        .dispatch(
            "affected",
            &json!({ "id": "src/caps.ts#leaf@1", "max_nodes": 2 }),
        )
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "affected by src/caps.ts#leaf@1: 2 nodes in 1 files (exact edges only)",
            "src/caps.ts",
            "  c1 (function) depth 1 <- calls at src/caps.ts:3:3",
            "  c2 (function) depth 1 <- calls at src/caps.ts:6:3",
            "(3 more not shown)",
        ]
    );
}

#[test]
fn max_depth_is_passed_through_and_adds_no_trailer() {
    let mut s = server(&[("src/caps.ts", FAN)]);
    let out = s
        .dispatch(
            "affected",
            &json!({ "id": "src/caps.ts#leaf@1", "max_depth": 1 }),
        )
        .unwrap();
    assert_eq!(out.lines().count(), 5, "{out}");
    assert!(!out.contains("more"), "{out}");
}

#[test]
fn hidden_possible_dependents_get_a_hint_trailer() {
    let mut s = possible_server();
    let out = s
        .dispatch("affected", &json!({ "id": "src/lib.ts#run@2" }))
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "affected by src/lib.ts#run@2: 0 nodes in 0 files (exact edges only)",
            "(3 more through possible edges; pass include_possible=true)",
        ]
    );
}

#[test]
fn included_possible_nodes_carry_a_label_and_no_hint() {
    let mut s = possible_server();
    let out = s
        .dispatch(
            "affected",
            &json!({ "id": "src/lib.ts#run@2", "include_possible": true }),
        )
        .unwrap();
    let got = lines(&out);
    assert!(
        got[0].starts_with("affected by src/lib.ts#run@2: 3 nodes in 2 files"),
        "{out}"
    );
    assert!(!got[0].contains("exact edges only"), "{out}");
    assert_eq!(
        got[1..],
        [
            "src/app.ts",
            "  go (function) depth 1 <- calls at src/app.ts:3:5 possible",
            "src/outer.ts",
            "  src/outer.ts (file) depth 2 <- imports at src/outer.ts:1:10",
            "  outer (function) depth 2 <- calls at src/outer.ts:3:3",
        ]
    );
    assert!(!out.contains("pass include_possible"), "{out}");
}

#[test]
fn json_format_equals_the_agents_result() {
    let mut s = possible_server();
    let out = s
        .dispatch(
            "affected",
            &json!({ "path": "src/lib.ts", "symbol": "run", "include_possible": true, "max_nodes": 2, "format": "json" }),
        )
        .unwrap();
    let got: Value = serde_json::from_str(&out).expect(&out);
    let mut agent = Agent::new();
    agent.open("src/lib.ts", LIB);
    agent.open("src/app.ts", APP);
    agent.open("src/outer.ts", OUTER);
    let target = NodeRef::At {
        path: "src/lib.ts".into(),
        symbol: Some("run".into()),
        line: None,
    };
    let opts = TraversalOpts {
        include_possible: true,
        max_depth: None,
        max_nodes: Some(2),
    };
    let result = agent.affected(None, &target, &opts).unwrap();
    assert_eq!(got, serde_json::to_value(result).unwrap());
}

#[test]
fn unknown_and_ambiguous_targets_are_distinct_tool_errors() {
    let mut s = server(&[("src/amb.ts", AMB)]);
    let unknown = s
        .dispatch(
            "affected",
            &json!({ "path": "src/amb.ts", "symbol": "nope" }),
        )
        .unwrap_err();
    let ambiguous = s
        .dispatch(
            "affected",
            &json!({ "path": "src/amb.ts", "symbol": "dup" }),
        )
        .unwrap_err();
    assert!(unknown.contains("nope"), "{unknown}");
    assert!(ambiguous.contains("src/amb.ts#dup@3"), "{ambiguous}");
}

#[test]
fn a_missing_target_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    assert!(s.dispatch("affected", &json!({})).is_err());
    assert!(s
        .dispatch("affected", &json!({ "id": "src/chain.ts#ghost@9" }))
        .is_err());
}

#[test]
fn affected_is_listed_with_its_arguments() {
    let list = crate::schema::tool_schemas();
    let t = list
        .iter()
        .find(|t| t["name"] == "affected")
        .expect("affected tool");
    let props = &t["inputSchema"]["properties"];
    for arg in [
        "path",
        "symbol",
        "line",
        "id",
        "include_possible",
        "max_depth",
        "max_nodes",
        "format",
    ] {
        assert!(props[arg].is_object(), "{arg}");
    }
}

#[test]
fn affected_is_annotated_read_only() {
    let hints = crate::tool_hints::hints("affected");
    assert_eq!(hints["readOnlyHint"], true);
    assert_eq!(hints["destructiveHint"], false);
}
