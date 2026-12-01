// tests for the http_links tool: json calls carry a host key, compact output is unchanged.
use super::*;

fn project(tag: &str, files: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-host-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir.to_str().unwrap().to_string()
}

fn run(root: &str, args: Value) -> Result<String, String> {
    let cache = std::env::temp_dir().join(format!("cortex-mcp-host-cache-{}", std::process::id()));
    let mut server = Server::new().with_cache_dir(cache);
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    server.dispatch("http_links", &args)
}

const SERVER: &str = "import express from \"express\";\nconst app = express();\nfunction h(req, res) {}\napp.get(\"/api/users\", h);\n";

#[test]
fn json_call_has_a_host_string_for_an_absolute_url() {
    let client = "fetch(\"https://api.example.com/api/users\");\n";
    let root = project(
        "abs",
        &[("web/client.ts", client), ("api/server.ts", SERVER)],
    );
    let text = run(&root, json!({ "root": root, "format": "json" })).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["links"][0]["call"]["host"], json!("api.example.com"));
}

#[test]
fn json_call_has_a_null_host_for_a_relative_url() {
    let client = "fetch(\"/api/users\");\n";
    let root = project(
        "rel",
        &[("web/client.ts", client), ("api/server.ts", SERVER)],
    );
    let text = run(&root, json!({ "root": root, "format": "json" })).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let call = v["links"][0]["call"].as_object().unwrap();
    assert_eq!(call.get("host"), Some(&Value::Null));
}

#[test]
fn json_unmatched_call_has_a_host_key_too() {
    let client = "fetch(\"https://other.example.com/missing\");\n";
    let root = project(
        "unm",
        &[("web/client.ts", client), ("api/server.ts", SERVER)],
    );
    let text = run(&root, json!({ "root": root, "format": "json" })).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["unmatched_calls"][0]["host"], json!("other.example.com"));
}

#[test]
fn compact_output_does_not_show_the_host() {
    let client = "fetch(\"https://api.example.com/api/users\");\n";
    let root = project(
        "compact",
        &[("web/client.ts", client), ("api/server.ts", SERVER)],
    );
    let want = [
        "1 links, 0 unmatched calls, 0 unmatched routes",
        "possible GET /api/users web/client.ts:1:1 -> /api/users api/server.ts:4:1 handler h api/server.ts:3:10",
    ]
    .join("\n");
    assert_eq!(run(&root, json!({ "root": root })), Ok(want));
}
