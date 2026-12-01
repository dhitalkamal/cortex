// tests for the http_links tool: unmatched calls that are not anchored show their raw source.
use super::*;

fn project(tag: &str, files: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-junk-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir.to_str().unwrap().to_string()
}

fn run(root: &str) -> Result<String, String> {
    let cache = std::env::temp_dir().join(format!("cortex-mcp-junk-cache-{}", std::process::id()));
    let mut server = Server::new().with_cache_dir(cache);
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    server.dispatch("http_links", &json!({ "root": root }))
}

#[test]
fn an_unanchored_unmatched_call_shows_its_raw_source_text() {
    let client = "const url = base();\nfetch(`${url}limit=10`);\n";
    let server = "import express from \"express\";\nconst app = express();\nfunction h(req, res) {}\napp.get(\"/:id\", h);\n";
    let root = project(
        "raw",
        &[("web/client.ts", client), ("api/server.ts", server)],
    );
    let want = [
        "0 links, 1 unmatched calls, 1 unmatched routes",
        "unmatched calls:",
        "  GET `${url}limit=10` web/client.ts:2:1",
        "unmatched routes:",
        "  GET /{} api/server.ts:4:1 express",
    ]
    .join("\n");
    assert_eq!(run(&root), Ok(want));
}
