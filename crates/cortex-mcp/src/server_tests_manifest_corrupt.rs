// tests that corrupt or old-format cache manifests are ignored and rebuilt, never fatal.
use super::*;

use cortex_agent::manifest::{Manifest, FORMAT_VERSION};

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("cortex-mcp-mcorrupt-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn root_fixture(tag: &str) -> std::path::PathBuf {
    let root = scratch(&format!("{tag}-root"));
    put(&root, "lib/util.py", "def helper():\n    return 1\n");
    put(&root, "top.py", "def top():\n    return 0\n");
    root
}

// bad contents: empty, truncated, invalid utf-8, wrong shape, older and newer versions, missing field
fn bad_variants() -> Vec<(&'static str, Vec<u8>)> {
    let e = r#"{"path":"top.py","size":1,"mtime":1,"hash":"00"}"#;
    vec![
        ("empty", vec![]),
        ("trunc", br#"{"version":1,"entries":[{"path":"to"#.to_vec()),
        ("garbage", vec![0xff, 0xfe, 0x00, 0x80, 0xc3, 0x28]),
        ("obj", b"{}".to_vec()),
        ("arr", b"[]".to_vec()),
        (
            "v0",
            format!(r#"{{"version":0,"entries":[{e}]}}"#).into_bytes(),
        ),
        (
            "v99",
            format!(r#"{{"version":99,"entries":[{e}]}}"#).into_bytes(),
        ),
        (
            "nofield",
            br#"{"version":1,"entries":[{"path":"top.py","size":1}]}"#.to_vec(),
        ),
    ]
}

fn mtime(file: &std::path::Path) -> std::time::SystemTime {
    std::fs::metadata(file).unwrap().modified().unwrap()
}

fn old_time() -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)
}

fn plant_old_mtime(file: &std::path::Path) {
    let f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    f.set_modified(old_time()).unwrap();
}

#[test]
fn load_project_rewrites_bad_manifest_with_current_entries() {
    for (tag, bytes) in bad_variants() {
        let root = root_fixture(&format!("lp-{tag}"));
        let cache = scratch(&format!("lp-{tag}-cache"));
        std::fs::write(cache.join("manifest.json"), &bytes).unwrap();
        let mut server = Server::new().with_cache_dir(cache.clone());
        server
            .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
            .unwrap_or_else(|e| panic!("{tag}: load_project failed: {e}"));
        let m = Manifest::read(&cache).unwrap_or_else(|e| panic!("{tag}: {e}"));
        assert_eq!(m.version, FORMAT_VERSION, "{tag}");
        let paths: Vec<&str> = m.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, vec!["lib/util.py", "top.py"], "{tag}");
    }
}

#[test]
fn codemap_regenerates_over_bad_recorded_manifest() {
    for (tag, bytes) in bad_variants() {
        let root = root_fixture(&format!("cm-{tag}"));
        let cache = scratch(&format!("cm-{tag}-cache"));
        let mut server = Server::new().with_cache_dir(cache.clone());
        server
            .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
            .unwrap();
        // stale-looking CODEMAP.md plus a bad freshness record
        let file = cache.join("CODEMAP.md");
        std::fs::write(&file, "stale placeholder\n").unwrap();
        plant_old_mtime(&file);
        std::fs::write(cache.join("codemap-manifest.json"), &bytes).unwrap();

        let out = server
            .dispatch("codemap", &json!({}))
            .unwrap_or_else(|e| panic!("{tag}: codemap failed: {e}"));

        assert_eq!(
            out.lines().next().unwrap(),
            file.display().to_string(),
            "{tag}"
        );
        assert_eq!(out.lines().nth(1).unwrap(), "2 modules, 2 files", "{tag}");
        assert_ne!(mtime(&file), old_time(), "{tag}: not regenerated");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("module lib\n"), "{tag}: {text}");
        let rec = std::fs::read_to_string(cache.join("codemap-manifest.json")).unwrap();
        let m: Manifest = serde_json::from_str(&rec).unwrap_or_else(|e| panic!("{tag}: {e}"));
        assert_eq!(m.version, FORMAT_VERSION, "{tag}");
        assert_eq!(m.entries.len(), 2, "{tag}");
    }
}

#[test]
fn other_version_record_with_matching_entries_never_counts_as_unchanged() {
    for version in [0u32, 99] {
        let root = root_fixture(&format!("old{version}"));
        let cache = scratch(&format!("old{version}-cache"));
        let mut server = Server::new().with_cache_dir(cache.clone());
        server
            .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
            .unwrap();
        server.dispatch("codemap", &json!({})).unwrap();
        // rewrite the record with identical entries but a different version
        let rec = cache.join("codemap-manifest.json");
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&rec).unwrap()).unwrap();
        v["version"] = json!(version);
        std::fs::write(&rec, serde_json::to_string(&v).unwrap()).unwrap();
        let file = cache.join("CODEMAP.md");
        plant_old_mtime(&file);

        server.dispatch("codemap", &json!({})).unwrap();

        assert_ne!(
            mtime(&file),
            old_time(),
            "version {version} suppressed regeneration"
        );
        let m: Manifest = serde_json::from_str(&std::fs::read_to_string(&rec).unwrap()).unwrap();
        assert_eq!(m.version, FORMAT_VERSION);
    }
}

#[test]
fn current_recorded_manifest_still_skips_regeneration() {
    let root = root_fixture("guard");
    let cache = scratch("guard-cache");
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    server.dispatch("codemap", &json!({})).unwrap();
    let file = cache.join("CODEMAP.md");
    plant_old_mtime(&file);
    server.dispatch("codemap", &json!({})).unwrap();
    assert_eq!(mtime(&file), old_time());
}
