// tests for codemap freshness: CODEMAP.md is rewritten only when the project changed on disk.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-cmfresh-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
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

// loaded server over a 2-file fixture, with its first codemap already written
fn first_run(tag: &str) -> (Server, std::path::PathBuf, std::path::PathBuf, String) {
    let root = scratch(&format!("{tag}-root"));
    put(&root, "lib/util.py", "def helper():\n    return 1\n");
    put(&root, "top.py", "def top():\n    return 0\n");
    let cache = scratch(&format!("{tag}-cache"));
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    let out = server.dispatch("codemap", &json!({})).unwrap();
    (server, root, cache, out)
}

#[test]
fn unchanged_project_does_not_rewrite_codemap() {
    let (mut server, _root, cache, first) = first_run("same");
    let file = cache.join("CODEMAP.md");
    let before = std::fs::read_to_string(&file).unwrap();
    plant_old_mtime(&file);

    let second = server.dispatch("codemap", &json!({})).unwrap();

    assert_eq!(second, first, "return value must match on the skipped call");
    assert_eq!(mtime(&file), old_time(), "CODEMAP.md was rewritten");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
}

#[test]
fn changed_project_regenerates_codemap() {
    let (mut server, root, cache, first) = first_run("chg");
    let file = cache.join("CODEMAP.md");
    assert_eq!(first.lines().nth(1).unwrap(), "2 modules, 2 files");
    plant_old_mtime(&file);

    // new file on disk, no load_project in between
    put(&root, "extra.py", "def brand_new_thing():\n    return 2\n");
    let second = server.dispatch("codemap", &json!({})).unwrap();

    assert_eq!(
        second.lines().nth(1).unwrap(),
        "2 modules, 3 files",
        "{second}"
    );
    assert_ne!(mtime(&file), old_time(), "CODEMAP.md was not regenerated");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("brand_new_thing"), "{text}");
}

#[test]
fn edited_file_regenerates_codemap() {
    let (mut server, root, cache, _first) = first_run("edit");
    let file = cache.join("CODEMAP.md");
    plant_old_mtime(&file);

    // same file set, different size and hash
    put(
        &root,
        "top.py",
        "def top():\n    return 0\n\ndef another_top_def():\n    return 5\n",
    );
    server.dispatch("codemap", &json!({})).unwrap();

    assert_ne!(mtime(&file), old_time(), "CODEMAP.md was not regenerated");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("another_top_def"), "{text}");
}

#[test]
fn deleted_codemap_is_regenerated_when_project_unchanged() {
    let (mut server, _root, cache, first) = first_run("del");
    let file = cache.join("CODEMAP.md");
    let before = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();

    let second = server.dispatch("codemap", &json!({})).unwrap();

    assert_eq!(second, first);
    assert!(file.exists(), "CODEMAP.md was not recreated");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
}

#[test]
fn cache_dir_holds_only_codemap_graph_and_manifest() {
    let (_server, _root, cache, _first) = first_run("two-files");
    let mut names: Vec<String> = std::fs::read_dir(&cache)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["CODEMAP.md", "graph.html", "manifest.json"]);
}

#[test]
fn load_project_after_change_does_not_make_stale_codemap_look_fresh() {
    let (mut server, root, cache, _first) = first_run("lp-between");
    let file = cache.join("CODEMAP.md");
    put(&root, "extra.py", "def brand_new_thing():\n    return 2\n");
    // reload rewrites manifest.json to the new state before codemap runs
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    plant_old_mtime(&file);

    let out = server.dispatch("codemap", &json!({})).unwrap();

    assert_eq!(out.lines().nth(1).unwrap(), "2 modules, 3 files", "{out}");
    assert_ne!(mtime(&file), old_time(), "stale CODEMAP.md looked fresh");
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("brand_new_thing"));

    // the call after that is unchanged, so it must not rewrite again
    plant_old_mtime(&file);
    server.dispatch("codemap", &json!({})).unwrap();
    assert_eq!(
        mtime(&file),
        old_time(),
        "unchanged call rewrote CODEMAP.md"
    );
}

#[test]
fn changed_then_unchanged_calls_regenerate_once_with_single_manifest() {
    let (mut server, root, cache, _first) = first_run("once");
    let file = cache.join("CODEMAP.md");
    put(&root, "extra.py", "def brand_new_thing():\n    return 2\n");
    plant_old_mtime(&file);
    server.dispatch("codemap", &json!({})).unwrap();
    assert_ne!(mtime(&file), old_time());
    plant_old_mtime(&file);
    server.dispatch("codemap", &json!({})).unwrap();
    assert_eq!(mtime(&file), old_time());
    assert!(!cache.join("codemap-manifest.json").exists());
}
