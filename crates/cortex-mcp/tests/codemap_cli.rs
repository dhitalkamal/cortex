// integration tests for `cortex-mcp codemap <root>`: refreshes the cache files without a client.
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cli-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// run the binary with stdin closed; env set on the child only, never on this process
fn run(args: &[&str], cache: &Path, home: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .args(args)
        .env("CORTEX_CACHE_DIR", cache)
        .env("HOME", home)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

// two-module python project, a cache dir and a fake home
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

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

#[test]
fn codemap_prints_path_and_writes_both_files() {
    let (root, cache, home) = fixture("ok");
    let out = run(&["codemap", root.to_str().unwrap()], &cache, &home);
    let file = cache.join("CODEMAP.md");
    assert_eq!(
        stdout(&out),
        format!("{}\n", file.display()),
        "stderr: {}",
        stderr(&out)
    );
    assert!(out.status.success(), "{:?}", out.status);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("module lib\n"), "{text}");
    assert!(text.contains("module app\n"), "{text}");
    assert!(cache.join("manifest.json").is_file());
}

#[test]
fn codemap_falls_back_to_home_cache_without_env_override() {
    let (root, _cache, home) = fixture("home");
    let out = Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .args(["codemap", root.to_str().unwrap()])
        .env_remove("CORTEX_CACHE_DIR")
        .env("HOME", &home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let printed = stdout(&out);
    let path = PathBuf::from(printed.trim_end_matches('\n'));
    assert!(
        path.starts_with(home.join(".cache").join("cortex")),
        "{printed}"
    );
    assert!(printed.ends_with("/CODEMAP.md\n"), "{printed}");
    assert!(path.is_file());
    assert!(path.parent().unwrap().join("manifest.json").is_file());
}

#[test]
fn second_run_prints_same_path_and_keeps_codemap_untouched() {
    let (root, cache, home) = fixture("twice");
    let args = ["codemap", root.to_str().unwrap()];
    let first = run(&args, &cache, &home);
    let file = cache.join("CODEMAP.md");
    assert_eq!(stdout(&first), format!("{}\n", file.display()));
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
    f.set_modified(old).unwrap();
    drop(f);
    let second = run(&args, &cache, &home);
    assert_eq!(stdout(&second), stdout(&first));
    assert!(second.status.success());
    let after = std::fs::metadata(&file).unwrap().modified().unwrap();
    assert_eq!(
        after, old,
        "CODEMAP.md was rewritten on an unchanged project"
    );
}

#[test]
fn missing_root_argument_prints_usage_to_stderr_only() {
    let (_root, cache, home) = fixture("noarg");
    let out = run(&["codemap"], &cache, &home);
    assert_eq!(stdout(&out), "", "stdout must stay empty");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("usage"), "{}", stderr(&out));
    assert!(!cache.join("CODEMAP.md").exists());
}

#[test]
fn nonexistent_root_fails_with_lowercase_message() {
    let (root, cache, home) = fixture("nodir");
    let missing = root.join("does-not-exist");
    let out = run(&["codemap", missing.to_str().unwrap()], &cache, &home);
    assert_eq!(stdout(&out), "", "stdout must stay empty");
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(!err.trim().is_empty());
    let first = err.trim_start().chars().next().unwrap();
    assert!(!first.is_uppercase(), "{err}");
    assert!(!cache.join("CODEMAP.md").exists());
}
