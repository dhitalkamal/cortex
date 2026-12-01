// shared guard for the node-based js logic tests. a check that cannot run must
// not pass: a missing node is a failure unless CORTEX_SKIP_NODE_TESTS=1.
#![allow(dead_code)]

use std::path::Path;
use std::process::Command;

// only a spawn failure counts as node missing; a harness that runs and exits
// non-zero is a real failure whatever the env says.
pub fn run_node_harness_with(
    node_bin: &str,
    skip_env: Option<&str>,
    harness: &Path,
    assets: &Path,
) -> Result<(), String> {
    let output = match Command::new(node_bin).arg(harness).arg(assets).output() {
        Ok(output) => output,
        Err(e) => {
            if skip_env == Some("1") {
                println!("skipping node harness: cannot run `{node_bin}` ({e}); CORTEX_SKIP_NODE_TESTS=1");
                return Ok(());
            }
            return Err(format!(
                "node is required but `{node_bin}` could not be spawned ({e}); \
                 the check did not run. install node, or set CORTEX_SKIP_NODE_TESTS=1 to skip"
            ));
        }
    };
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "node harness {} failed ({})\nstdout:\n{}\nstderr:\n{}",
        harness.display(),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

// reads the real env, uses `node` from PATH, and panics with the message on Err.
pub fn run_node_harness(harness_file: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let harness = root.join(harness_file);
    let assets = root.join("assets/map");
    let skip = std::env::var("CORTEX_SKIP_NODE_TESTS").ok();
    if let Err(msg) = run_node_harness_with("node", skip.as_deref(), &harness, &assets) {
        panic!("{msg}");
    }
}
