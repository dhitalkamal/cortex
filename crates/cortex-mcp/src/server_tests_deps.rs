// tests for the compact text output of the dependencies tool.
use super::*;

fn root() -> String {
    format!("{}/fixtures/deps", env!("CARGO_MANIFEST_DIR"))
}

// dispatch dependencies for a project-relative file of the deps fixture
fn deps_of(file: &str) -> String {
    let root = root();
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let path = format!("{root}/{file}");
    server
        .dispatch("dependencies", &json!({ "path": path }))
        .unwrap()
}

#[test]
fn both_lists_non_empty_are_relative_paths_under_headers() {
    // mid.rs imports base.rs and is imported by top.rs
    assert_eq!(
        deps_of("src/mid.rs"),
        "depends on:\nsrc/base.rs\nused by:\nsrc/top.rs"
    );
}

#[test]
fn empty_depends_on_shows_none() {
    // base.rs imports nothing
    assert_eq!(
        deps_of("src/base.rs"),
        "depends on:\nnone\nused by:\nsrc/mid.rs"
    );
}

#[test]
fn empty_used_by_shows_none() {
    // top.rs is imported by nothing
    assert_eq!(
        deps_of("src/top.rs"),
        "depends on:\nsrc/mid.rs\nused by:\nnone"
    );
}

// dispatch dependencies on mid.rs with an extra format argument
fn deps_with_format(format: Value) -> Result<String, String> {
    let root = root();
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let path = format!("{root}/src/mid.rs");
    server.dispatch("dependencies", &json!({ "path": path, "format": format }))
}

#[test]
fn json_format_is_byte_identical_to_previous_pretty_output() {
    let root = root();
    let mut agent = Agent::new();
    agent.load_project(&root);
    let id = agent.id_of(&format!("{root}/src/mid.rs")).unwrap();
    let expected = pretty(&agent.dependencies(id));
    // fixture must have non-empty lists so the layout is really pinned
    assert!(expected.contains("base.rs") && expected.contains("top.rs"));
    assert_eq!(deps_with_format(json!("json")).unwrap(), expected);
}

#[test]
fn explicit_compact_format_equals_default_output() {
    assert_eq!(
        deps_with_format(json!("compact")).unwrap(),
        "depends on:\nsrc/base.rs\nused by:\nsrc/top.rs"
    );
}

#[test]
fn invalid_format_is_rejected_naming_allowed_values() {
    for bad in [json!("xml"), json!(""), json!("JSON"), json!("Compact")] {
        let err = deps_with_format(bad.clone()).expect_err("must reject bad format");
        assert!(err.contains("compact") && err.contains("json"), "{err}");
        assert!(err.contains(bad.as_str().unwrap()), "{err}");
    }
    for bad in [json!(1), json!(true), json!(null), json!(["json"])] {
        let res = deps_with_format(bad.clone());
        assert!(res.is_err(), "accepted format {bad}: {res:?}");
    }
}

#[test]
fn schema_advertises_optional_format_enum_on_dependencies() {
    let mut server = Server::new();
    let res = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .unwrap();
    let tools = res["result"]["tools"].as_array().unwrap().clone();
    let t = tools.iter().find(|t| t["name"] == "dependencies").unwrap();
    let f = &t["inputSchema"]["properties"]["format"];
    assert_eq!(f["type"], "string");
    assert_eq!(f["enum"], json!(["compact", "json"]));
    let required = t["inputSchema"]["required"].as_array();
    assert!(required.is_none_or(|r| !r.iter().any(|x| x == "format")));
    let desc = t["description"].as_str().unwrap();
    assert!(desc.contains("compact"), "{desc}");
    assert!(desc.contains("format=\"json\""), "{desc}");
}
