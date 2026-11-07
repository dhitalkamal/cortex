// tests for the optional `format` argument (compact or json) on the 8 compact tools.
use super::*;

const FORMAT_TOOLS: [&str; 11] = [
    "find_usages",
    "callers",
    "callees",
    "goto_definition",
    "diagnostics",
    "outline",
    "overview",
    "context",
    "methods",
    "subtypes",
    "supertypes",
];

fn fixture(name: &str) -> String {
    format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn loaded(name: &str) -> (Server, Agent, String) {
    let root = fixture(name);
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let mut agent = Agent::new();
    agent.load_project(&root);
    (server, agent, root)
}

// args for one tool, built against the fixture it runs on
fn args_for(tool: &str, root: &str) -> Value {
    let util = format!("{root}/src/util.rs");
    match tool {
        "find_usages" | "goto_definition" | "context" | "callers" => {
            json!({ "path": util, "symbol": "helper" })
        }
        // helper has no callees, so use run_a which calls it
        "callees" => json!({ "path": format!("{root}/src/a.rs"), "symbol": "run_a" }),
        // the compact fixture has no types; an empty listing still renders
        "methods" | "subtypes" | "supertypes" => json!({ "name": "helper" }),
        _ => json!({}),
    }
}

// the exact pretty json the tool returned before the compact work
fn expected_json(tool: &str, agent: &Agent, root: &str) -> String {
    let util = agent.id_of(&format!("{root}/src/util.rs"));
    let byte = || agent.locate(util.unwrap(), "helper").unwrap();
    match tool {
        "find_usages" => pretty(&agent.find_usages(util.unwrap(), byte())),
        "goto_definition" => pretty(&agent.goto_definition(util.unwrap(), byte())),
        "callers" => pretty(&agent.callers(util.unwrap(), "helper")),
        "callees" => {
            let a = agent.id_of(&format!("{root}/src/a.rs")).unwrap();
            pretty(&agent.callees(a, "run_a"))
        }
        "diagnostics" => pretty(&agent.diagnostics()),
        "outline" => pretty(&agent.outline()),
        "overview" => pretty(&agent.overview()),
        "context" => pretty(&agent.context(util.unwrap(), byte()).unwrap()),
        "methods" => pretty(&agent.methods("helper")),
        "subtypes" => pretty(&agent.subtypes("helper")),
        "supertypes" => pretty(&agent.supertypes("helper")),
        other => panic!("{other}"),
    }
}

// engine order may vary, so compare as a multiset of lines: this still pins
// the pretty-printed layout (indentation, field order) byte for byte per line.
fn sorted_lines(s: &str) -> Vec<String> {
    let mut v: Vec<String> = s.lines().map(str::to_string).collect();
    v.sort();
    v
}

// sort every array (recursively) by its elements' json text, so nested
// arrays such as context usages compare order-insensitively
fn canon(v: Value) -> Value {
    match v {
        Value::Array(a) => {
            let mut a: Vec<Value> = a.into_iter().map(canon).collect();
            a.sort_by_key(Value::to_string);
            Value::Array(a)
        }
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, canon(v))).collect()),
        other => other,
    }
}

// tools that need util.rs only make sense on the compact fixture
fn assert_json_matches(tool: &str, fixture_name: &str) {
    let (mut server, agent, root) = loaded(fixture_name);
    let mut args = args_for(tool, &root);
    args["format"] = json!("json");
    let out = server.dispatch(tool, &args).unwrap();
    let expected = expected_json(tool, &agent, &root);

    let got: Value =
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{tool}: not json ({e}): {out}"));
    let want: Value = serde_json::from_str(&expected).unwrap();
    // arrays: order-insensitive; objects: plain equality
    match (&got, &want) {
        (Value::Array(g), Value::Array(w)) => {
            let mut g: Vec<String> = g.iter().map(Value::to_string).collect();
            let mut w: Vec<String> = w.iter().map(Value::to_string).collect();
            g.sort();
            w.sort();
            assert_eq!(g, w, "{tool}");
        }
        _ => assert_eq!(canon(got.clone()), canon(want.clone()), "{tool}"),
    }
    assert_eq!(sorted_lines(&out), sorted_lines(&expected), "{tool}: {out}");
    // an empty value pretty-prints as exactly "[]", with no indent to find
    assert!(
        expected == "[]" || out.contains("\n  "),
        "{tool} not pretty-printed: {out}"
    );
}

#[test]
fn json_format_matches_agent_value_on_compact_fixture() {
    for tool in FORMAT_TOOLS {
        if tool != "diagnostics" {
            assert_json_matches(tool, "compact");
        }
    }
}

#[test]
fn json_format_matches_agent_value_for_diagnostics_on_diag_fixture() {
    let (_, agent, _) = loaded("diag");
    assert!(
        !agent.diagnostics().is_empty(),
        "diag fixture needs problems"
    );
    assert_json_matches("diagnostics", "diag");
}

#[test]
fn json_format_for_overview_and_outline_on_diag_fixture() {
    assert_json_matches("overview", "diag");
    assert_json_matches("outline", "diag");
}

#[test]
fn explicit_compact_equals_absent_format() {
    for (tool, fx) in [
        ("find_usages", "compact"),
        ("callers", "compact"),
        ("callees", "compact"),
        ("goto_definition", "compact"),
        ("outline", "compact"),
        ("overview", "compact"),
        ("context", "compact"),
        ("diagnostics", "diag"),
    ] {
        let (mut server, _, root) = loaded(fx);
        let base = args_for(tool, &root);
        let absent = server.dispatch(tool, &base).unwrap();
        let mut with = base.clone();
        with["format"] = json!("compact");
        let explicit = server.dispatch(tool, &with).unwrap();
        assert_eq!(sorted_lines(&explicit), sorted_lines(&absent), "{tool}");
        assert!(
            !explicit.trim_start().starts_with(['[', '{']),
            "{tool}: {explicit}"
        );
    }
}

#[test]
fn invalid_format_values_are_rejected_naming_allowed_values() {
    let (mut server, _, root) = loaded("compact");
    for tool in FORMAT_TOOLS {
        for bad in ["xml", "", "JSON", "Compact"] {
            let mut args = args_for(tool, &root);
            args["format"] = json!(bad);
            let err = server
                .dispatch(tool, &args)
                .expect_err(&format!("{tool} must reject format {bad:?}"));
            assert!(
                err.contains("compact") && err.contains("json"),
                "{tool}: {err}"
            );
            assert!(err.contains(bad), "{tool}: {err}");
        }
    }
}

#[test]
fn non_string_format_is_rejected() {
    let (mut server, _, root) = loaded("compact");
    for tool in FORMAT_TOOLS {
        for bad in [json!(1), json!(true), json!(null), json!(["json"])] {
            let mut args = args_for(tool, &root);
            args["format"] = bad.clone();
            let res = server.dispatch(tool, &args);
            assert!(res.is_err(), "{tool} accepted format {bad}: {res:?}");
        }
    }
}

#[test]
fn bad_format_fails_before_engine_work() {
    // nothing loaded and no file args: only format validation can produce
    // an error that names the allowed values.
    for tool in ["outline", "overview", "diagnostics"] {
        let mut server = Server::new();
        let err = server
            .dispatch(tool, &json!({ "format": "xml" }))
            .expect_err(tool);
        assert!(
            err.contains("compact") && err.contains("json"),
            "{tool}: {err}"
        );
    }
    // file-based tools with a missing file: format error wins over file error
    for tool in [
        "find_usages",
        "callers",
        "callees",
        "goto_definition",
        "context",
    ] {
        let mut server = Server::new();
        let err = server
            .dispatch(
                tool,
                &json!({ "path": "nope.rs", "symbol": "x", "format": "xml" }),
            )
            .expect_err(tool);
        assert!(
            err.contains("compact") && err.contains("json"),
            "{tool}: {err}"
        );
    }
}

fn tools_list() -> Vec<Value> {
    let mut server = Server::new();
    let res = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .unwrap();
    res["result"]["tools"].as_array().unwrap().clone()
}

#[test]
fn schema_advertises_format_enum_on_all_formatted_tools() {
    let tools = tools_list();
    for name in FORMAT_TOOLS {
        let t = tools.iter().find(|t| t["name"] == name).expect(name);
        let f = &t["inputSchema"]["properties"]["format"];
        assert_eq!(f["type"], "string", "{name}");
        assert_eq!(f["enum"], json!(["compact", "json"]), "{name}");
        let required = t["inputSchema"]["required"].as_array();
        assert!(
            required.is_none_or(|r| !r.iter().any(|x| x == "format")),
            "{name}: format must be optional"
        );
        let desc = t["description"].as_str().unwrap();
        assert!(desc.contains("compact"), "{name}: {desc}");
        assert!(desc.contains("format=\"json\""), "{name}: {desc}");
    }
}

#[test]
fn schema_has_no_format_on_other_tools() {
    let tools = tools_list();
    for name in [
        "open_file",
        "load_project",
        "rename",
        "quick_fixes",
        "apply_quick_fix",
        "extract",
        "inline",
        "source",
    ] {
        let t = tools.iter().find(|t| t["name"] == name).expect(name);
        assert!(
            t["inputSchema"]["properties"].get("format").is_none(),
            "{name} must not have format"
        );
    }
}

// methods, subtypes and supertypes answered in pretty JSON while every other
// listing tool gives compact lines (warden cortex tour)
#[test]
fn type_listings_are_compact_by_default() {
    let mut server = Server::new();
    let src = "trait Draw {}\nstruct W;\nimpl W {\n    fn go(&self) {}\n}\nimpl Draw for W {}\n";
    server
        .dispatch("open_file", &json!({ "path": "src/t.rs", "text": src }))
        .unwrap();
    let methods = server.dispatch("methods", &json!({ "name": "W" })).unwrap();
    assert_eq!(methods, "src/t.rs:4:8: fn go(&self) {}");
    let subs = server
        .dispatch("subtypes", &json!({ "name": "Draw" }))
        .unwrap();
    assert!(subs.starts_with("src/t.rs:2:"), "{subs}");
    let json_out = server
        .dispatch("methods", &json!({ "name": "W", "format": "json" }))
        .unwrap();
    assert!(json_out.trim_start().starts_with('['), "{json_out}");
}
