//! Runs the node harness in tests/js/groups_logic.js over the page's own
//! scripts (T5.4): big-repo mode choice, group building, group links and the
//! expand/collapse state. Skips, passing, when `node` is not installed.
use std::path::PathBuf;
use std::process::Command;

#[test]
fn group_functions_pass_the_node_harness() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let harness = root.join("tests/js/groups_logic.js");
    let assets = root.join("assets/map");
    let out = match Command::new("node").arg(&harness).arg(&assets).output() {
        Ok(out) => out,
        Err(_) => {
            println!("skipped: node not found");
            return;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "node harness failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
