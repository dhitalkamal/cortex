// rename, extract, inline and apply_quick_fix change cortex's in-memory copy
// of a file only. Their result used to be a bare `applied: true`, so a caller
// believed the file on disk had changed (warden cortex tour, issue 5). Each
// result and each tool description now says where the edit lives.
use super::*;

const SRC: &str = "fn helper() -> i32 {\n    let x = 1;\n    missing();\n    x\n}\n";

fn opened() -> Server {
    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "src/m.rs", "text": SRC }))
        .unwrap();
    server
}

fn edit_results() -> Vec<(&'static str, Value)> {
    let x = SRC.find("let x").unwrap() + 4;
    // a selection extract accepts: a call that reads no locals
    let call = SRC.find("missing()").unwrap();
    let calls = [
        (
            "rename",
            json!({ "path": "src/m.rs", "symbol": "helper", "new_name": "assist" }),
        ),
        ("inline", json!({ "path": "src/m.rs", "byte": x })),
        (
            "extract",
            json!({ "path": "src/m.rs", "start": call, "end": call + 9, "name": "part" }),
        ),
        (
            "apply_quick_fix",
            json!({ "path": "src/m.rs", "symbol": "missing" }),
        ),
    ];
    calls
        .into_iter()
        .map(|(tool, args)| {
            let out = opened().dispatch(tool, &args).unwrap();
            (tool, serde_json::from_str(&out).unwrap())
        })
        .collect()
}

#[test]
fn every_edit_result_says_it_is_in_memory_only() {
    for (tool, v) in edit_results() {
        assert_eq!(v["applied"], json!(true), "{tool}: {v}");
        assert_eq!(v["on_disk"], json!(false), "{tool}: {v}");
        let note = v["note"].as_str().unwrap_or_default();
        assert!(note.contains("source"), "{tool}: {v}");
    }
}

#[test]
fn every_edit_tool_description_says_the_file_on_disk_is_unchanged() {
    let tools = tool_schemas();
    for name in ["rename", "extract", "inline", "apply_quick_fix"] {
        let t = tools.iter().find(|t| t["name"] == name).expect(name);
        let d = t["description"].as_str().unwrap();
        assert!(d.contains("in memory"), "{name}: {d}");
    }
}
