// tests for the http_links tool: calls matched to routes across loaded projects.
use super::*;

const OLD_TOOLS: [&str; 22] = [
    "open_file",
    "codemap",
    "load_project",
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
    "rename",
    "dependencies",
    "diagnostics",
    "quick_fixes",
    "apply_quick_fix",
    "extract",
    "inline",
    "save",
    "source",
];

// explicit "\n" joins so no indentation is ever stripped from a fixture line
fn lines(parts: &[&str]) -> String {
    format!("{}\n", parts.join("\n"))
}

// express server: line 3 declares `list` (name at column 10), line 4 registers the route
fn server_src(extra: &[&str]) -> String {
    let mut parts = vec![
        "import express from \"express\";",
        "const app = express();",
        "function list(req, res) {}",
        "app.get(\"/users\", list);",
    ];
    parts.extend_from_slice(extra);
    lines(&parts)
}

// unique scratch dir under the system temp dir, removed first if stale
fn project(tag: &str, files: &[(&str, String)]) -> String {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-http-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir.to_str().unwrap().to_string()
}

fn server_for(roots: &[&str]) -> Server {
    let cache = std::env::temp_dir().join(format!("cortex-mcp-http-cache-{}", std::process::id()));
    let mut server = Server::new().with_cache_dir(cache);
    for root in roots {
        server
            .dispatch("load_project", &json!({ "root": root }))
            .unwrap();
    }
    server
}

fn mono(tag: &str, client: &str, extra: &[&str]) -> String {
    project(
        tag,
        &[
            ("web/client.ts", client.to_string()),
            ("api/server.ts", server_src(extra)),
        ],
    )
}

const LINK: &str =
    "exact GET /users web/client.ts:1:1 -> /users api/server.ts:4:1 handler list api/server.ts:3:10";

#[test]
fn a_monorepo_call_and_route_make_one_exact_link_line() {
    let root = mono("mono", "fetch(\"/users\");\n", &[]);
    let mut server = server_for(&[&root]);
    let text = server.dispatch("http_links", &json!({ "root": root }));
    let want = format!("1 links, 0 unmatched calls, 0 unmatched routes\n{LINK}");
    assert_eq!(text, Ok(want));
}

#[test]
fn unmatched_calls_and_routes_get_their_own_sections() {
    let client = lines(&["fetch(\"/users\");", "fetch(\"/missing\");"]);
    let root = mono("unmatched", &client, &["app.post(\"/other\", list);"]);
    let mut server = server_for(&[&root]);
    let text = server.dispatch("http_links", &json!({ "root": root }));
    let want = [
        "1 links, 1 unmatched calls, 1 unmatched routes",
        LINK,
        "unmatched calls:",
        "  GET /missing web/client.ts:2:1",
        "unmatched routes:",
        "  POST /other api/server.ts:5:1 express",
    ]
    .join("\n");
    assert_eq!(text, Ok(want));
}

#[test]
fn only_unmatched_calls_leave_out_the_routes_section() {
    let root = project("calls_only", &[("client.ts", lines(&["fetch(\"/x\");"]))]);
    let mut server = server_for(&[&root]);
    let text = server.dispatch("http_links", &json!({ "root": root }));
    let want =
        "0 links, 1 unmatched calls, 0 unmatched routes\nunmatched calls:\n  GET /x client.ts:1:1";
    assert_eq!(text, Ok(want.to_string()));
}

#[test]
fn a_project_with_no_http_at_all_prints_only_the_zero_summary() {
    let root = project("empty", &[("a.rs", "fn a() {}\n".to_string())]);
    let mut server = server_for(&[&root]);
    let text = server.dispatch("http_links", &json!({ "root": root }));
    assert_eq!(
        text,
        Ok("0 links, 0 unmatched calls, 0 unmatched routes".to_string())
    );
}

#[test]
fn backend_root_takes_routes_from_a_second_loaded_project_with_own_relative_paths() {
    let client = "fetch(\"/users\");\n".to_string();
    let front = project("front", &[("web/client.ts", client)]);
    let back = project("back", &[("api/server.ts", server_src(&[]))]);
    let mut server = server_for(&[&front, &back]);
    let args = json!({ "root": front, "backend_root": back });
    let text = server.dispatch("http_links", &args);
    let want = format!("1 links, 0 unmatched calls, 0 unmatched routes\n{LINK}");
    assert_eq!(text, Ok(want));
}

#[test]
fn without_backend_root_routes_in_another_project_are_not_used() {
    let client = "fetch(\"/users\");\n".to_string();
    let front = project("front_only", &[("web/client.ts", client)]);
    let back = project("back_only", &[("api/server.ts", server_src(&[]))]);
    let mut server = server_for(&[&front, &back]);
    let text = server.dispatch("http_links", &json!({ "root": front }));
    let want = "0 links, 1 unmatched calls, 0 unmatched routes\nunmatched calls:\n  GET /users web/client.ts:1:1";
    assert_eq!(text, Ok(want.to_string()));
}

#[test]
fn json_format_is_the_whole_links_value_with_absolute_paths() {
    let extra = ["app.post(\"/other\", list);"];
    let root = mono("json", "fetch(\"/users\");\n", &extra);
    let mut server = server_for(&[&root]);
    let args = json!({ "root": root, "format": "json" });
    let text = server.dispatch("http_links", &args).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let client = format!("{root}/web/client.ts");
    let api = format!("{root}/api/server.ts");
    assert_eq!(v["unmatched_calls"], json!([]));
    let links = v["links"].as_array().unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["confidence"], json!("exact"));
    assert_eq!(links[0]["call"]["method"], json!("GET"));
    assert_eq!(links[0]["call"]["path_template"], json!("/users"));
    assert_eq!(links[0]["call"]["path"], json!(client));
    assert_eq!(links[0]["call"]["line"], json!(1));
    assert_eq!(links[0]["call"]["column"], json!(1));
    assert_eq!(links[0]["route"]["path"], json!(api));
    assert_eq!(links[0]["route"]["line"], json!(4));
    assert_eq!(links[0]["route"]["column"], json!(1));
    assert_eq!(
        links[0]["route"]["handler"],
        json!({ "name": "list", "path": api, "line": 3, "column": 10 })
    );
    let routes = v["unmatched_routes"].as_array().unwrap();
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0]["method"], json!("POST"));
    assert_eq!(routes[0]["framework"], json!("express"));
    assert_eq!(routes[0]["path"], json!(api));
}

#[test]
fn json_route_without_a_resolvable_handler_has_a_null_handler() {
    let src = lines(&[
        "import express from \"express\";",
        "const app = express();",
        "app.get(\"/users\", (req, res) => {});",
    ]);
    let client = "fetch(\"/users\");\n".to_string();
    let root = project("null_handler", &[("client.ts", client), ("server.ts", src)]);
    let mut server = server_for(&[&root]);
    let args = json!({ "root": root, "format": "json" });
    let v: Value = serde_json::from_str(&server.dispatch("http_links", &args).unwrap()).unwrap();
    assert_eq!(v["links"][0]["route"]["handler"], Value::Null);
}

#[test]
fn a_missing_root_is_an_error_like_other_tools() {
    let mut server = Server::new();
    let err = server.dispatch("http_links", &json!({}));
    assert_eq!(err, Err("missing argument: root".to_string()));
}

#[test]
fn a_root_with_no_loaded_files_asks_for_load_project() {
    let mut server = Server::new();
    let err = server.dispatch("http_links", &json!({ "root": "/nowhere/x" }));
    assert_eq!(
        err,
        Err("no loaded files under /nowhere/x; call load_project first".to_string())
    );
}

#[test]
fn a_backend_root_with_no_loaded_files_names_that_root() {
    let root = mono("no_backend", "fetch(\"/users\");\n", &[]);
    let mut server = server_for(&[&root]);
    let args = json!({ "root": root, "backend_root": "/nowhere/back" });
    let err = server.dispatch("http_links", &args);
    assert_eq!(
        err,
        Err("no loaded files under /nowhere/back; call load_project first".to_string())
    );
}

#[test]
fn the_tool_is_listed_with_its_schema_and_the_old_tools_remain() {
    let mut server = Server::new();
    let res = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .unwrap();
    let tools = res["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for old in OLD_TOOLS {
        assert!(names.contains(&old), "missing {old}");
    }
    let t = tools
        .iter()
        .find(|t| t["name"] == "http_links")
        .expect("http_links listed");
    let props = &t["inputSchema"]["properties"];
    assert_eq!(props["root"]["type"], json!("string"));
    assert_eq!(props["backend_root"]["type"], json!("string"));
    assert_eq!(props["format"]["type"], json!("string"));
    assert_eq!(props["format"]["enum"], json!(["compact", "json"]));
    assert_eq!(t["inputSchema"]["required"], json!(["root"]));
}

#[test]
fn the_same_request_twice_gives_identical_text() {
    let client = lines(&["fetch(\"/users\");", "fetch(\"/missing\");"]);
    let root = mono("determinism", &client, &["app.post(\"/other\", list);"]);
    let mut server = server_for(&[&root]);
    let args = json!({ "root": root });
    let first = server.dispatch("http_links", &args).unwrap();
    let second = server.dispatch("http_links", &args).unwrap();
    assert!(
        first.starts_with("1 links, 1 unmatched calls, 1 unmatched routes"),
        "{first}"
    );
    assert_eq!(first, second);
}
