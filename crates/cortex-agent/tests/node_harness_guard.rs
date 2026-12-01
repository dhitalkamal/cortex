//! The node harness guard: a missing node fails unless CORTEX_SKIP_NODE_TESTS=1.
#[path = "common/node_harness.rs"]
mod node_harness;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use node_harness::run_node_harness_with;

const MISSING: &str = "cortex-no-such-node-binary";

fn node_present() -> bool {
    Command::new("node").arg("--version").output().is_ok()
}

// real-node tests skip only when node is absent AND the skip env is set.
fn skip_real_node_tests() -> bool {
    if node_present() {
        return false;
    }
    assert_eq!(
        std::env::var("CORTEX_SKIP_NODE_TESTS").as_deref(),
        Ok("1"),
        "node is required for this test; set CORTEX_SKIP_NODE_TESTS=1 to skip"
    );
    true
}

fn script(tag: &str, body: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_node_guard_{}_{tag}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("harness.js");
    fs::write(&path, body).unwrap();
    path
}

#[test]
fn missing_node_without_skip_env_fails_naming_node_and_the_env_var() {
    let err = run_node_harness_with(MISSING, None, Path::new("h.js"), Path::new("a")).unwrap_err();
    assert!(err.contains("node"), "message should name node: {err}");
    assert!(
        err.contains("CORTEX_SKIP_NODE_TESTS"),
        "message should name the env var: {err}"
    );
}

#[test]
fn missing_node_with_skip_env_one_skips() {
    let out = run_node_harness_with(MISSING, Some("1"), Path::new("h.js"), Path::new("a"));
    assert_eq!(out, Ok(()));
}

#[test]
fn missing_node_with_empty_skip_env_still_fails() {
    let out = run_node_harness_with(MISSING, Some(""), Path::new("h.js"), Path::new("a"));
    assert!(out.is_err(), "empty value must not skip");
}

#[test]
fn missing_node_with_skip_env_zero_still_fails() {
    let out = run_node_harness_with(MISSING, Some("0"), Path::new("h.js"), Path::new("a"));
    assert!(out.is_err(), "0 must not skip");
}

#[test]
fn a_failing_harness_returns_its_stderr() {
    if skip_real_node_tests() {
        return;
    }
    let h = script("fail", "console.error('boom-marker'); process.exit(1);");
    let err = run_node_harness_with("node", None, &h, Path::new("a")).unwrap_err();
    assert!(err.contains("boom-marker"), "stderr missing: {err}");
}

#[test]
fn a_passing_harness_is_ok() {
    if skip_real_node_tests() {
        return;
    }
    let h = script("pass", "process.exit(0);");
    assert_eq!(
        run_node_harness_with("node", None, &h, Path::new("a")),
        Ok(())
    );
}
