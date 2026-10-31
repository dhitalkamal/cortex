// guard: loading the same tree into two fresh agents gives identical file ids,
// and ids follow sorted relative path order, so read_dir order never leaks
// through collect_sources into the engine.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// relative paths in the order the walk must assign ids. "a.py" sorts before
// "a/x.py" because '.' < '/'.
const SORTED: [&str; 7] = [
    "a.py",
    "a/x.py",
    "b.py",
    "bad.py",
    "c.py",
    "nested/deep/z.py",
    "util.py",
];

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_det_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

// created in sorted order: tmpfs lists newest first, so an unsorted walk comes
// out reversed; hashed filesystems (ext4) scramble it instead. either way the
// ids must still follow sorted order. same-named defs across several files.
fn build_tree(root: &Path) {
    write(
        root,
        "a.py",
        "from util import helper\n\ndef run_a():\n    return helper(1)\n",
    );
    write(root, "a/x.py", "def helper(x):\n    return x * 2\n");
    write(
        root,
        "b.py",
        "from util import helper\n\ndef helper2():\n    return helper(2)\n",
    );
    write(root, "bad.py", "def broken():\n    return missing_fn()\n");
    write(
        root,
        "c.py",
        "from util import helper\n\ndef run_c():\n    return helper(4)\n",
    );
    write(root, "nested/deep/z.py", "def helper(x):\n    return x\n");
    write(root, "util.py", "def helper(x):\n    return x + 1\n");
}

fn ids_after_load(root: &Path) -> (usize, Vec<(String, Option<u32>)>) {
    let mut agent = Agent::new();
    let n = agent.load_project(root.to_str().unwrap());
    let ids = SORTED
        .iter()
        .map(|rel| {
            let full = root.join(rel);
            (rel.to_string(), agent.id_of(full.to_str().unwrap()))
        })
        .collect();
    (n, ids)
}

#[test]
fn two_loads_of_one_tree_give_identical_file_ids() {
    let root = temp_root("same");
    build_tree(&root);

    let first = ids_after_load(&root);
    let second = ids_after_load(&root);

    assert_eq!(first.0, SORTED.len());
    assert!(first.1.iter().all(|(_, id)| id.is_some()), "{:?}", first.1);
    assert_eq!(first, second);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn file_ids_are_assigned_in_sorted_relative_path_order() {
    let root = temp_root("order");
    build_tree(&root);

    let (_, ids) = ids_after_load(&root);
    let got: Vec<u32> = ids.iter().map(|(_, id)| id.unwrap()).collect();
    let mut want = got.clone();
    want.sort();
    want.dedup();

    assert_eq!(got, want, "ids for {SORTED:?} must ascend in that order");
    assert_eq!(want.len(), SORTED.len(), "ids must be distinct");
    let _ = fs::remove_dir_all(&root);
}
