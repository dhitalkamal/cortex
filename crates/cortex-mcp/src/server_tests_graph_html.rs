// tests that the codemap tool also writes graph.html next to CODEMAP.md, with the same freshness rules.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-ghtml-{}-{tag}", std::process::id()));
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
}

// loaded server over the fixture, with its first codemap already written
fn first_run(tag: &str) -> (Server, std::path::PathBuf, std::path::PathBuf) {
    let root = scratch(&format!("{tag}-root"));
    fixture(&root);
    let cache = scratch(&format!("{tag}-cache"));
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    server.dispatch("codemap", &json!({})).unwrap();
    assert!(
        cache.join("graph.html").exists(),
        "graph.html was not written"
    );
    (server, root, cache)
}

// a known old mtime, far from now, so a rewrite is always visible
fn old_time() -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)
}

fn plant_old_mtime(file: &std::path::Path) {
    let f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    f.set_modified(old_time()).unwrap();
}

fn mtime(file: &std::path::Path) -> std::time::SystemTime {
    std::fs::metadata(file).unwrap().modified().unwrap()
}

#[test]
fn codemap_writes_offline_graph_html_next_to_codemap() {
    let (_server, _root, cache) = first_run("write");
    let file = cache.join("graph.html");
    assert!(file.exists(), "graph.html was not written");
    let html = std::fs::read_to_string(&file).unwrap();
    let head = html.trim_start().to_lowercase();
    assert!(
        head.starts_with("<!doctype html") || head.starts_with("<html"),
        "{}",
        &html[..html.len().min(80)]
    );
    assert!(!html.contains("http"), "graph.html must be offline");
}

#[test]
fn graph_html_is_byte_identical_across_servers_and_cache_dirs() {
    let (mut server, _root, cache) = first_run("det-a");
    let a = std::fs::read(cache.join("graph.html")).unwrap();
    // repeat run on the same server after the cache file is removed
    std::fs::remove_file(cache.join("graph.html")).unwrap();
    server.dispatch("codemap", &json!({})).unwrap();
    let again = std::fs::read(cache.join("graph.html")).unwrap();
    assert_eq!(a, again);

    // fresh server, fresh cache dir, identical project content
    let (_server2, _root2, cache2) = first_run("det-b");
    let b = std::fs::read(cache2.join("graph.html")).unwrap();
    assert_eq!(a, b, "graph.html differs between servers");
}

#[test]
fn unchanged_project_does_not_rewrite_graph_html() {
    let (mut server, _root, cache) = first_run("same");
    let file = cache.join("graph.html");
    std::fs::write(&file, "SENTINEL").unwrap();
    plant_old_mtime(&file);

    server.dispatch("codemap", &json!({})).unwrap();

    assert_eq!(mtime(&file), old_time(), "graph.html was rewritten");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "SENTINEL");
}

#[test]
fn changed_project_regenerates_graph_html() {
    let (mut server, root, cache) = first_run("chg");
    let file = cache.join("graph.html");
    let before = std::fs::read_to_string(&file).unwrap();
    plant_old_mtime(&file);

    // new file referencing an existing symbol
    put(
        &root,
        "extra_user.py",
        "from lib.util import helper\n\ndef extra():\n    return helper()\n",
    );
    server.dispatch("codemap", &json!({})).unwrap();

    assert_ne!(mtime(&file), old_time(), "graph.html was not regenerated");
    let after = std::fs::read_to_string(&file).unwrap();
    assert_ne!(after, before);
    assert!(
        after.contains("extra_user.py"),
        "new file missing from page"
    );
}

#[test]
fn deleted_graph_html_is_recreated_when_project_unchanged() {
    let (mut server, _root, cache) = first_run("del");
    let file = cache.join("graph.html");
    let before = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();

    server.dispatch("codemap", &json!({})).unwrap();

    assert!(file.exists(), "graph.html was not recreated");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}
