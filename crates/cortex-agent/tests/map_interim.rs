// tests for Agent::map_interim_json: file nodes plus import edges, root-relative.
use std::path::{Path, PathBuf};

use cortex_agent::Agent;
use serde_json::json;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mapinterim-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn fixture(root: &Path) {
    put(root, "pkg/util.py", "def helper():\n    return 1\n");
    put(
        root,
        "main.py",
        "from pkg.util import helper\n\ndef run():\n    return helper()\n",
    );
    put(root, "solo.py", "def alone():\n    return 0\n");
}

fn file_node(p: &str) -> serde_json::Value {
    json!({"id": p, "kind": "file", "name": p, "path": p, "line": 1, "public": true})
}

#[test]
fn interim_json_has_file_nodes_and_import_edges_exactly() {
    let root = scratch("exact");
    fixture(&root);
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let got = agent.map_interim_json(root.to_str().unwrap());
    let want = json!({
        "nodes": [file_node("main.py"), file_node("pkg/util.py"), file_node("solo.py")],
        "edges": [{"from": "main.py", "to": "pkg/util.py", "kind": "imports",
                   "confidence": "exact", "path": "main.py", "line": 1, "column": 1}]
    });
    assert_eq!(got, want);
}

#[test]
fn interim_json_skips_files_outside_the_root() {
    let base = scratch("outside");
    let root = base.join("proj");
    fixture(&root);
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let other = base.join("outside.py");
    agent.open(other.to_str().unwrap(), "def o():\n    return 1\n");
    let got = agent.map_interim_json(root.to_str().unwrap());
    let ids: Vec<String> = got["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, ["main.py", "pkg/util.py", "solo.py"]);
}

#[test]
fn interim_json_twice_is_equal() {
    let root = scratch("twice");
    fixture(&root);
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let r = root.to_str().unwrap();
    assert_eq!(agent.map_interim_json(r), agent.map_interim_json(r));
}
