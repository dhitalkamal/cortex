// integration tests for `cortex-mcp codemap <root>`: refreshes the cache files without a client.
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cortex_agent::manifest::cache_dir_for;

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

// CORTEX_CACHE_DIR is a base: the repo's files live in its name-hash subdir
fn repo_dir(root: &Path, cache: &Path, home: &Path) -> PathBuf {
    cache_dir_for(root, Some(cache.to_str().unwrap()), Some(home))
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
    let dir = repo_dir(&root, &cache, &home);
    let file = dir.join("CODEMAP.md");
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
    assert!(
        !cache.join("CODEMAP.md").exists(),
        "base dir must hold no files"
    );
    assert!(!cache.join("manifest.json").exists());
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["CODEMAP.md", "graph.html", "manifest.json"]);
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
    let file = repo_dir(&root, &cache, &home).join("CODEMAP.md");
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
    assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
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
    assert!(!repo_dir(&missing, &cache, &home)
        .join("CODEMAP.md")
        .exists());
    assert!(!cache.join("CODEMAP.md").exists());
}

#[test]
fn two_repos_sharing_one_cache_base_get_separate_subdirs() {
    let (root_a, cache, home) = fixture("shareA");
    let root_b = scratch("shareB-root");
    put(&root_b, "only/thing.py", "def solo():\n    return 9\n");
    let a = run(&["codemap", root_a.to_str().unwrap()], &cache, &home);
    let b = run(&["codemap", root_b.to_str().unwrap()], &cache, &home);
    assert!(a.status.success() && b.status.success());
    let pa = PathBuf::from(stdout(&a).trim_end());
    let pb = PathBuf::from(stdout(&b).trim_end());
    assert_ne!(pa, pb);
    assert_eq!(pa.parent().unwrap(), repo_dir(&root_a, &cache, &home));
    assert_eq!(pb.parent().unwrap(), repo_dir(&root_b, &cache, &home));
    assert_eq!(pa.parent().unwrap().parent().unwrap(), cache);
    assert_eq!(pb.parent().unwrap().parent().unwrap(), cache);
    let ta = std::fs::read_to_string(&pa).unwrap();
    let tb = std::fs::read_to_string(&pb).unwrap();
    assert!(ta.contains("module lib\n") && !ta.contains("solo"), "{ta}");
    assert!(tb.contains("solo") && !tb.contains("module lib\n"), "{tb}");
}
