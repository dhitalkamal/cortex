// initialize answers the client's protocol version when cortex speaks it, and
// every tool says whether it reads, edits memory, or writes to disk.
use super::*;
use crate::protocol::LATEST_PROTOCOL;

fn negotiated(requested: Option<&str>) -> String {
    let mut server = Server::new();
    let params = match requested {
        Some(v) => {
            json!({ "protocolVersion": v, "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } })
        }
        None => json!({ "capabilities": {} }),
    };
    let resp = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params }))
        .unwrap();
    resp["result"]["protocolVersion"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn a_supported_version_is_echoed() {
    for v in ["2024-11-05", "2025-06-18", "2025-11-25"] {
        assert_eq!(negotiated(Some(v)), v);
    }
}

// 2025-03-26 requires accepting json-rpc batches, which cortex does not, so
// it falls back to the newest version that is older than the request
#[test]
fn an_unsupported_version_gets_the_newest_older_one() {
    assert_eq!(negotiated(Some("2025-03-26")), "2024-11-05");
}

#[test]
fn a_newer_unknown_or_missing_version_gets_the_latest() {
    assert_eq!(negotiated(Some("2099-01-01")), LATEST_PROTOCOL);
    assert_eq!(negotiated(Some("2023-01-01")), LATEST_PROTOCOL);
    assert_eq!(negotiated(None), LATEST_PROTOCOL);
}

fn annotations(name: &str) -> Value {
    let tools = crate::schema::tool_schemas();
    let tool = tools
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("no tool {name}"));
    tool["annotations"].clone()
}

#[test]
fn every_tool_is_annotated_as_closed_world() {
    for t in crate::schema::tool_schemas() {
        let a = &t["annotations"];
        assert!(a["readOnlyHint"].is_boolean(), "{}", t["name"]);
        assert_eq!(a["openWorldHint"], json!(false), "{}", t["name"]);
    }
}

#[test]
fn queries_are_read_only() {
    for name in [
        "outline",
        "overview",
        "context",
        "find_usages",
        "callers",
        "callees",
        "methods",
        "subtypes",
        "supertypes",
        "goto_definition",
        "dependencies",
        "diagnostics",
        "quick_fixes",
        "source",
    ] {
        assert_eq!(annotations(name)["readOnlyHint"], json!(true), "{name}");
    }
}

// in-memory edits change what later queries see but never touch a user file
#[test]
fn memory_edits_are_not_read_only_and_not_destructive() {
    for name in [
        "open_file",
        "rename",
        "extract",
        "inline",
        "apply_quick_fix",
    ] {
        let a = annotations(name);
        assert_eq!(a["readOnlyHint"], json!(false), "{name}");
        assert_eq!(a["destructiveHint"], json!(false), "{name}");
    }
}

#[test]
fn save_is_the_only_destructive_tool() {
    let a = annotations("save");
    assert_eq!(a["readOnlyHint"], json!(false));
    assert_eq!(a["destructiveHint"], json!(true));
    let destructive: Vec<Value> = crate::schema::tool_schemas()
        .into_iter()
        .filter(|t| t["annotations"]["destructiveHint"] == json!(true))
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(destructive, vec![json!("save")]);
}

// load_project and codemap write their artifacts to the cache dir, not the
// project, and doing it twice changes nothing more
#[test]
fn cache_writers_are_idempotent_and_not_destructive() {
    for name in ["load_project", "codemap"] {
        let a = annotations(name);
        assert_eq!(a["readOnlyHint"], json!(false), "{name}");
        assert_eq!(a["destructiveHint"], json!(false), "{name}");
        assert_eq!(a["idempotentHint"], json!(true), "{name}");
    }
}
