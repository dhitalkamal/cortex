// tests for the http_links tool: a call with a variable base shows as a possible link in compact output.
use super::*;

fn project(tag: &str, files: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-base-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir.to_str().unwrap().to_string()
}

fn run(root: &str) -> Result<String, String> {
    let cache = std::env::temp_dir().join(format!("cortex-mcp-base-cache-{}", std::process::id()));
    let mut server = Server::new().with_cache_dir(cache);
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    server.dispatch("http_links", &json!({ "root": root }))
}

#[test]
fn a_variable_base_call_shows_as_a_possible_link() {
    let client = "fetch(`${API}/users`);\n";
    let server = "import express from \"express\";\nconst app = express();\nfunction h(req, res) {}\napp.get(\"/users\", h);\n";
    let root = project(
        "link",
        &[("web/client.ts", client), ("api/server.ts", server)],
    );
    let want = [
        "1 links, 0 unmatched calls, 0 unmatched routes",
        "possible GET {}/users web/client.ts:1:1 -> /users api/server.ts:4:1 handler h api/server.ts:3:10",
    ]
    .join("\n");
    assert_eq!(run(&root), Ok(want));
}
