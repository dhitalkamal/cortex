// integration tests: `cortex-mcp codemap <root>` survives a garbage manifest in the cache dir.
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cortex_agent::manifest::{cache_dir_for, Manifest, FORMAT_VERSION};

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-clicorr-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// run the binary with stdin closed; env set on the child only
fn run(root: &Path, cache: &Path, home: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .args(["codemap", root.to_str().unwrap()])
        .env("CORTEX_CACHE_DIR", cache)
        .env("HOME", home)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = scratch(&format!("{tag}-root"));
    put(&root, "lib/util.py", "def helper():\n    return 1\n");
    put(
        &root,
        "app/main.py",
        "from lib.util import helper\n\ndef run():\n    return helper()\n",
    );
    (
        root,
        scratch(&format!("{tag}-cache")),
        scratch(&format!("{tag}-home")),
    )
}

// a manifest file must parse as a current-version manifest of the 2 project files
fn assert_valid(cache: &Path, name: &str) {
    let text = std::fs::read_to_string(cache.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let m: Manifest = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(m.version, FORMAT_VERSION, "{name}");
    let paths: Vec<&str> = m.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, vec!["app/main.py", "lib/util.py"], "{name}");
}

fn check(tag: &str, bytes: &[u8]) {
    let (root, cache, home) = fixture(tag);
    // CORTEX_CACHE_DIR is a base: the repo's files live in its name-hash subdir
    let dir = cache_dir_for(&root, Some(cache.to_str().unwrap()), Some(&home));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manifest.json"), bytes).unwrap();
    std::fs::write(dir.join("CODEMAP.md"), "stale\n").unwrap();
    let out = run(&root, &cache, &home);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{tag}: {:?} {err}", out.status);
    let printed = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        printed,
        format!("{}\n", dir.join("CODEMAP.md").display()),
        "{tag}"
    );
    assert!(
        std::fs::read_to_string(dir.join("CODEMAP.md"))
            .unwrap()
            .contains("module lib\n"),
        "{tag}: CODEMAP.md not regenerated"
    );
    assert_valid(&dir, "manifest.json");
    assert!(!dir.join("codemap-manifest.json").exists(), "{tag}");
}

#[test]
fn garbage_bytes_in_manifest() {
    check("garbage", &[0xff, 0xfe, 0x00, 0x80, 0xc3, 0x28]);
}

#[test]
fn empty_and_truncated_manifests() {
    check("empty", b"");
    check("trunc", br#"{"version":1,"entries":[{"pa"#);
}

#[test]
fn wrong_shape_and_old_version_manifests() {
    check("obj", b"{}");
    check("arr", b"[]");
    check("v0", br#"{"version":0,"entries":[]}"#);
    check("v99", br#"{"version":99,"entries":[]}"#);
}
