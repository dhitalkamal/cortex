// whole-project loading of mixed ts, tsx, js and jsx files: the real walk
// must pick up all four extensions and index a definition from each.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// a unique temp directory for this test run, cleaned up at the end.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_tj_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn load_project_indexes_ts_tsx_js_and_jsx_files() {
    let root = temp_root("mixed");
    write(&root, "a.ts", "export function fromTs() { return 1; }\n");
    write(
        &root,
        "B.tsx",
        "export function FromTsx() { return <div>hi</div>; }\n",
    );
    write(&root, "c.js", "export function fromJs() { return 2; }\n");
    write(
        &root,
        "D.jsx",
        "export function FromJsx() { return <span>hi</span>; }\n",
    );

    let mut agent = Agent::new();
    let loaded = agent.load_project(root.to_str().unwrap());
    assert_eq!(loaded, 4, "all four files should be indexed");

    let names: Vec<String> = agent.outline().into_iter().map(|d| d.name).collect();
    for want in ["fromTs", "FromTsx", "fromJs", "FromJsx"] {
        assert!(
            names.iter().any(|n| n == want),
            "missing definition {want}, found {names:?}"
        );
    }

    let _ = fs::remove_dir_all(&root);
}
