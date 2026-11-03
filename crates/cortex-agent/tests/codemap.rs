// tests for the directory-module codemap text built from a loaded project.
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-codemap-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn map_of(root: &Path) -> String {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent.codemap(root.to_str().unwrap())
}

#[test]
fn map_lists_modules_sorted_with_counts_top_defs_and_edges() {
    let root = scratch("exact");
    put(&root, "top.py", "def top():\n    return 0\n");
    put(
        &root,
        "lib/util.py",
        "def helper():\n    return 1\n\ndef alpha():\n    return 2\n\ndef beta():\n    return 3\n\ndef zed():\n    return 4\n",
    );
    // same-module import: must not show up as a module dependency
    put(
        &root,
        "lib/more.py",
        "from lib.util import zed\n\ndef more_fn():\n    return zed()\n",
    );
    put(
        &root,
        "app/main.py",
        "from lib.util import helper, beta\n\ndef run():\n    return helper() + helper() + beta()\n",
    );
    put(&root, "notes.txt", "not source");
    let want = "\
module .
files: 1
top defs: top (0)
depends on: none
module app
files: 1
top defs: run (0)
depends on: lib
module lib
files: 2
top defs: helper (3), beta (2), zed (2)
depends on: none
";
    assert_eq!(map_of(&root), want);
}

#[test]
fn small_map_has_no_truncation_line() {
    let root = scratch("small");
    put(&root, "a/x.py", "def x():\n    return 1\n");
    let map = map_of(&root);
    assert!(map.contains("module a\n"), "{map}");
    assert!(
        !map.lines().any(|l| l.starts_with("[truncated")),
        "unexpected truncation: {map}"
    );
    assert!(map.chars().count() <= 8000);
}

#[test]
fn oversized_map_keeps_every_top_level_area_without_truncation() {
    let root = scratch("big");
    for i in 0..200 {
        let defs: String = (0..4)
            .map(|j| format!("def fn_{i:03}_{j}():\n    return {j}\n\n"))
            .collect();
        put(&root, &format!("dir_{i:03}/mod_{i:03}.py"), &defs);
    }
    let map = map_of(&root);
    assert!(map.chars().count() <= 8000, "len {}", map.chars().count());
    // no alphabetical cut-off marker
    assert!(
        !map.lines().any(|l| l.starts_with("[truncated")),
        "truncation marker present"
    );
    // every top-level area survives, first to last
    for i in 0..200 {
        let name = format!("dir_{i:03}");
        assert!(map.contains(&name), "missing area {name}");
    }
    // every line is of the normal shape (the compact form uses the same
    // module/files prefixes)
    for line in map.lines() {
        assert!(
            line.starts_with("module ")
                || line.starts_with("files: ")
                || line.starts_with("top defs: ")
                || line.starts_with("depends on: "),
            "partial or odd line: {line:?}"
        );
    }
    assert!(map.is_ascii());
}
