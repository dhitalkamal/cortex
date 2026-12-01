// tests for the map_page tool: MAP.html written to the injected cache dir.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-mappage-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn fixture(root: &std::path::Path) {
    put(root, "lib/util.py", "def helper():\n    return 1\n");
    put(
        root,
        "top.py",
        "from lib.util import helper\n\ndef top():\n    return helper()\n",
    );
    put(root, "solo.py", "def alone():\n    return 0\n");
}

fn loaded(tag: &str) -> (Server, std::path::PathBuf, std::path::PathBuf) {
    let root = scratch(&format!("{tag}-root"));
    fixture(&root);
    let cache = scratch(&format!("{tag}-cache"));
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    (server, root, cache)
}

#[test]
fn map_page_writes_file_and_returns_path_and_counts() {
    let (mut server, _root, cache) = loaded("write");
    let out = server.dispatch("map_page", &json!({})).unwrap();
    let file = cache.join("MAP.html");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert_eq!(lines[0], file.to_str().unwrap());
    assert_eq!(lines[1], "6 nodes, 5 edges");
    assert!(file.exists(), "MAP.html was not written");
}

#[test]
fn map_page_without_a_project_is_an_error() {
    let cache = scratch("noproj-cache");
    let mut server = Server::new().with_cache_dir(cache);
    let err = server.dispatch("map_page", &json!({})).unwrap_err();
    assert_eq!(err, "no project loaded");
}

#[test]
fn map_page_twice_writes_byte_identical_files() {
    let (mut server, _root, cache) = loaded("twice");
    server.dispatch("map_page", &json!({})).unwrap();
    let first = std::fs::read(cache.join("MAP.html")).unwrap();
    server.dispatch("map_page", &json!({})).unwrap();
    let second = std::fs::read(cache.join("MAP.html")).unwrap();
    assert_eq!(first, second);
}

#[test]
fn map_page_is_listed_with_idempotent_write_annotations() {
    let tools = crate::schema::tool_schemas();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "map_page")
        .expect("map_page not listed");
    let a = &tool["annotations"];
    assert_eq!(a["readOnlyHint"], json!(false));
    assert_eq!(a["destructiveHint"], json!(false));
    assert_eq!(a["idempotentHint"], json!(true));
}

#[test]
fn map_page_embeds_the_real_map_data_of_the_project() {
    let (mut server, root, cache) = loaded("embed");
    server.dispatch("map_page", &json!({})).unwrap();
    let html = std::fs::read_to_string(cache.join("MAP.html")).unwrap();
    let open = "<script type=\"application/json\" id=\"map-data\">";
    let start = html.find(open).expect("map-data block missing") + open.len();
    let end = html[start..].find("</script>").unwrap() + start;
    let embedded: serde_json::Value = serde_json::from_str(&html[start..end]).unwrap();

    let mut agent = cortex_agent::Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert_eq!(embedded, agent.map_page_json(root.to_str().unwrap()));

    for key in [
        "nodes",
        "edges",
        "entry_points",
        "dead_code",
        "problems",
        "clusters",
    ] {
        assert!(embedded.get(key).is_some(), "missing key {key}");
    }
    // interim data is file-only, so a def node proves the real builder ran
    let has_def = embedded["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["kind"] != json!("file"));
    assert!(has_def, "no def node in embedded nodes");
}
