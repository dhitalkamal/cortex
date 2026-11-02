// tests for the codemap tool: file written to the injected cache dir.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-codemap-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn codemap_writes_file_and_returns_path_and_summary() {
    let root = scratch("root");
    put(&root, "lib/util.py", "def helper():\n    return 1\n");
    put(
        &root,
        "app/main.py",
        "from lib.util import helper\n\ndef run():\n    return helper()\n",
    );
    put(&root, "top.py", "def top():\n    return 0\n");
    let cache = scratch("cache");
    let root_str = root.to_str().unwrap();
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root_str }))
        .unwrap();
    let out = server.dispatch("codemap", &json!({})).unwrap();

    let file = cache.join("CODEMAP.md");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert_eq!(lines[0], file.to_str().unwrap());
    assert_eq!(lines[1], "3 modules, 3 files");

    let mut agent = cortex_agent::Agent::new();
    agent.load_project(root_str);
    let modules = agent.codemap(root_str);
    assert!(!modules.is_empty());
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.starts_with(&modules),
        "modules prefix differs:\n{text}"
    );
}

#[test]
fn codemap_without_project_errors() {
    let cache = scratch("noproj-cache");
    let mut server = Server::new().with_cache_dir(cache.clone());
    let err = server.dispatch("codemap", &json!({})).unwrap_err();
    assert_eq!(err, "no project loaded");
    assert!(!cache.join("CODEMAP.md").exists());
}

#[test]
fn codemap_is_listed_in_tool_schemas() {
    let names: Vec<String> = crate::schema::tool_schemas()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(names.contains(&"codemap".to_string()), "{names:?}");
}
