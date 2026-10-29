// tests that load_project writes a manifest into the injected cache dir.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("cortex-mcp-manifest-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn load_project_writes_manifest_into_injected_cache_dir() {
    let root = scratch("root");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(root.join("src/b.rs"), "fn b() {}\n").unwrap();
    std::fs::write(root.join("readme.txt"), "skip me").unwrap();
    let cache = scratch("cache");
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    let text = std::fs::read_to_string(cache.join("manifest.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let paths: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec!["a.rs", "src/b.rs"]);
    assert_eq!(v["version"], json!(1));
    assert_eq!(v["entries"][0]["size"], json!(10));
}
