// tests for the path tool: compact text, json equal to the agent's PathResult,
// errors, and the tool listing.
use super::*;
use cortex_agent::{Agent, NodeRef, TraversalOpts};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";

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
fn compact_output_is_a_header_and_one_line_per_step() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "path": "src/chain.ts", "symbol": "a", "to_path": "src/chain.ts", "to_symbol": "c" }),
        )
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "path src/chain.ts#a@5 -> src/chain.ts#c@1 (2 hops, exact edges only)",
            "  -> src/chain.ts#b@2 (function) via calls at src/chain.ts:6:3",
            "  -> src/chain.ts#c@1 (function) via calls at src/chain.ts:3:3",
        ]
    );
}

#[test]
fn ids_name_both_ends_the_same_way_as_symbols() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let by_sym = s
        .dispatch(
            "path",
            &json!({ "path": "src/chain.ts", "symbol": "a", "to_path": "src/chain.ts", "to_symbol": "c" }),
        )
        .unwrap();
    let by_id = s
        .dispatch(
            "path",
            &json!({ "id": "src/chain.ts#a@5", "to_id": "src/chain.ts#c@1" }),
        )
        .unwrap();
    assert_eq!(by_sym, by_id);
}

#[test]
fn a_line_picks_the_end_among_same_named_defs() {
    let src = "export function dup() {}\nexport class A {\n  dup() {}\n}\nexport function user() {\n  dup();\n}\n";
    let mut s = server(&[("src/amb.ts", src)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "id": "src/amb.ts#user@5", "to_path": "src/amb.ts", "to_symbol": "dup", "to_line": 1 }),
        )
        .unwrap();
    assert_eq!(
        lines(&out)[0],
        "path src/amb.ts#user@5 -> src/amb.ts#dup@1 (1 hops, exact edges only)"
    );
}

#[test]
fn no_path_is_one_line_without_a_hint_when_nothing_connects() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "id": "src/chain.ts#c@1", "to_id": "src/chain.ts#a@5" }),
        )
        .unwrap();
    assert_eq!(
        lines(&out),
        vec!["no path from src/chain.ts#c@1 to src/chain.ts#a@5 (exact edges only)"]
    );
}

#[test]
fn no_path_has_a_hint_line_when_possible_edges_would_connect() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "id": "src/app.ts#go@2", "to_id": "src/lib.ts#run@2" }),
        )
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "no path from src/app.ts#go@2 to src/lib.ts#run@2 (exact edges only)",
            "(a path exists through possible edges; pass include_possible=true)",
        ]
    );
}

#[test]
fn included_possible_steps_carry_a_label_and_no_hint() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "id": "src/app.ts#go@2", "to_id": "src/lib.ts#run@2", "include_possible": true }),
        )
        .unwrap();
    assert_eq!(
        lines(&out)[1..],
        ["  -> src/lib.ts#run@2 (method) via calls possible at src/app.ts:3:5"]
    );
    assert!(!out.contains("pass include_possible"), "{out}");
}

#[test]
fn max_depth_is_passed_through() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "id": "src/chain.ts#a@5", "to_id": "src/chain.ts#c@1", "max_depth": 1 }),
        )
        .unwrap();
    assert!(out.starts_with("no path from "), "{out}");
}

#[test]
fn json_format_equals_the_agents_result() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "path",
            &json!({ "path": "src/app.ts", "symbol": "go", "to_path": "src/lib.ts", "to_symbol": "run", "include_possible": true, "format": "json" }),
        )
        .unwrap();
    let got: Value = serde_json::from_str(&out).expect(&out);
    let mut agent = Agent::new();
    agent.open("src/lib.ts", LIB);
    agent.open("src/app.ts", APP);
    let at = |path: &str, symbol: &str| NodeRef::At {
        path: path.into(),
        symbol: Some(symbol.into()),
        line: None,
    };
    let opts = TraversalOpts {
        include_possible: true,
        ..Default::default()
    };
    let result = agent
        .path_between(
            None,
            &at("src/app.ts", "go"),
            &at("src/lib.ts", "run"),
            &opts,
        )
        .unwrap();
    assert_eq!(got, serde_json::to_value(result).unwrap());
}

#[test]
fn unknown_symbol_on_either_end_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let bad_from = s
        .dispatch(
            "path",
            &json!({ "path": "src/chain.ts", "symbol": "nope", "to_id": "src/chain.ts#c@1" }),
        )
        .unwrap_err();
    let bad_to = s
        .dispatch(
            "path",
            &json!({ "id": "src/chain.ts#a@5", "to_path": "src/chain.ts", "to_symbol": "nope" }),
        )
        .unwrap_err();
    assert!(!bad_from.is_empty() && !bad_to.is_empty());
    assert_ne!(bad_from, bad_to);
}

#[test]
fn a_missing_end_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    assert!(s.dispatch("path", &json!({})).is_err());
    assert!(s
        .dispatch("path", &json!({ "id": "src/chain.ts#a@5" }))
        .is_err());
    assert!(s
        .dispatch("path", &json!({ "to_id": "src/chain.ts#c@1" }))
        .is_err());
    assert!(s
        .dispatch(
            "path",
            &json!({ "id": "src/chain.ts#a@5", "to_symbol": "c" })
        )
        .is_err());
}

#[test]
fn path_is_listed_with_its_arguments() {
    let list = crate::schema::tool_schemas();
    let t = list
        .iter()
        .find(|t| t["name"] == "path")
        .expect("path tool");
    let props = &t["inputSchema"]["properties"];
    for arg in [
        "path",
        "symbol",
        "line",
        "id",
        "to_path",
        "to_symbol",
        "to_line",
        "to_id",
        "include_possible",
        "max_depth",
        "format",
    ] {
        assert!(props[arg].is_object(), "{arg}");
    }
}

#[test]
fn path_is_annotated_read_only() {
    let hints = crate::tool_hints::hints("path");
    assert_eq!(hints["readOnlyHint"], true);
    assert_eq!(hints["destructiveHint"], false);
}
