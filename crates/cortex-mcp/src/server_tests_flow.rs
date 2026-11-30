// tests for the flow tool: compact text, json equal to the agent's Flow,
// errors, and the tool listing.
use super::*;
use cortex_agent::{Agent, NodeRef, TraversalOpts};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const REC: &str = "export function f(n: number) {\n  f(n);\n}\n";
const FAN: &str = "export function m1() {}\nexport function n1() { m1(); }\nexport function n2() {}\nexport function n3() {}\nexport function top() { n1(); n2(); n3(); }\n";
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
fn compact_output_is_one_indented_line_per_step() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let out = s
        .dispatch("flow", &json!({ "path": "src/chain.ts", "symbol": "a" }))
        .unwrap();
    assert_eq!(
        lines(&out),
        vec![
            "flow src/chain.ts#a@5 (function) depth 4, exact calls only",
            "src/chain.ts#a@5 (function)",
            "  src/chain.ts#b@2 (function) <- src/chain.ts:6:3 calls",
            "    src/chain.ts#c@1 (function) <- src/chain.ts:3:3 calls",
        ]
    );
}

#[test]
fn id_argument_starts_the_same_tree() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let by_sym = s
        .dispatch("flow", &json!({ "path": "src/chain.ts", "symbol": "a" }))
        .unwrap();
    let by_id = s
        .dispatch("flow", &json!({ "id": "src/chain.ts#a@5" }))
        .unwrap();
    assert_eq!(by_sym, by_id);
}

#[test]
fn cycle_steps_are_marked() {
    let mut s = server(&[("src/rec.ts", REC)]);
    let out = s
        .dispatch("flow", &json!({ "path": "src/rec.ts", "symbol": "f" }))
        .unwrap();
    assert_eq!(
        lines(&out)[2],
        "  src/rec.ts#f@1 (function) <- src/rec.ts:2:3 calls [cycle]"
    );
}

#[test]
fn omitted_steps_end_with_a_count_line() {
    let mut s = server(&[("src/fan.ts", FAN)]);
    let out = s
        .dispatch(
            "flow",
            &json!({ "path": "src/fan.ts", "symbol": "top", "max_nodes": 3 }),
        )
        .unwrap();
    assert_eq!(lines(&out).last(), Some(&"(2 more not shown)"));
    assert_eq!(out.lines().filter(|l| l.contains(" <- ")).count(), 2);
}

#[test]
fn hidden_possible_edges_end_with_a_hint_line() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch("flow", &json!({ "path": "src/app.ts", "symbol": "go" }))
        .unwrap();
    assert_eq!(
        lines(&out).last(),
        Some(&"(1 possible edges hidden; pass include_possible=true)")
    );
    assert!(
        !out.contains("possible calls") && !out.contains(" calls possible"),
        "{out}"
    );
}

#[test]
fn included_possible_hops_carry_a_label_and_no_hint() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "flow",
            &json!({ "path": "src/app.ts", "symbol": "go", "include_possible": true }),
        )
        .unwrap();
    assert_eq!(
        lines(&out)[1..],
        [
            "src/app.ts#go@2 (function)",
            "  src/lib.ts#mk@4 (function) <- src/app.ts:4:3 calls",
            "    src/lib.ts#K@1 (class) <- src/lib.ts:4:38 calls",
            "  src/lib.ts#run@2 (method) <- src/app.ts:3:5 calls possible",
        ]
    );
}

#[test]
fn json_format_equals_the_agents_flow() {
    let mut s = server(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let out = s
        .dispatch(
            "flow",
            &json!({ "path": "src/app.ts", "symbol": "go", "include_possible": true, "format": "json" }),
        )
        .unwrap();
    let got: Value = serde_json::from_str(&out).expect(&out);
    let mut agent = Agent::new();
    agent.open("src/lib.ts", LIB);
    agent.open("src/app.ts", APP);
    let from = NodeRef::At {
        path: "src/app.ts".into(),
        symbol: Some("go".into()),
        line: None,
    };
    let opts = TraversalOpts {
        include_possible: true,
        ..Default::default()
    };
    let want = serde_json::to_value(agent.flow(None, &from, false, &opts).unwrap()).unwrap();
    assert_eq!(got, want);
}

#[test]
fn include_references_is_passed_through() {
    let src = "export function u() {}\nexport function w() {\n  const h = u;\n  return h;\n}\n";
    let mut s = server(&[("src/r.ts", src)]);
    let base = json!({ "path": "src/r.ts", "symbol": "w" });
    let off = s.dispatch("flow", &base).unwrap();
    let on = s
        .dispatch(
            "flow",
            &json!({ "path": "src/r.ts", "symbol": "w", "include_references": true }),
        )
        .unwrap();
    assert_eq!(off.lines().count(), 2, "{off}");
    assert_eq!(on.lines().count(), 3, "{on}");
    assert!(
        on.contains("src/r.ts#u@1 (function) <- src/r.ts:3:13 references"),
        "{on}"
    );
}

#[test]
fn unknown_symbol_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    let err = s
        .dispatch("flow", &json!({ "path": "src/chain.ts", "symbol": "nope" }))
        .unwrap_err();
    assert!(!err.is_empty());
}

#[test]
fn missing_path_and_id_is_a_tool_error() {
    let mut s = server(&[("src/chain.ts", CHAIN)]);
    assert!(s.dispatch("flow", &json!({})).is_err());
    assert!(s.dispatch("flow", &json!({ "symbol": "a" })).is_err());
}

#[test]
fn flow_is_listed_with_its_arguments() {
    let list = crate::schema::tool_schemas();
    let t = list
        .iter()
        .find(|t| t["name"] == "flow")
        .expect("flow tool");
    let props = &t["inputSchema"]["properties"];
    for arg in [
        "path",
        "symbol",
        "line",
        "id",
        "include_references",
        "include_possible",
        "max_depth",
        "max_nodes",
        "format",
    ] {
        assert!(props[arg].is_object(), "{arg}");
    }
}

#[test]
fn flow_is_annotated_read_only() {
    let hints = crate::tool_hints::hints("flow");
    assert_eq!(hints["readOnlyHint"], true);
    assert_eq!(hints["destructiveHint"], false);
}
