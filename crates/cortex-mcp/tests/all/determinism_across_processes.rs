// guard: separate cortex-mcp processes (separate hash seeds) loading the same
// project print byte-identical overview, outline and diagnostics output.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const RUNS: usize = 3;
const TOOLS: [&str; 3] = ["overview", "outline", "diagnostics"];

// drive one server process over stdio: load_project, then each tool in turn.
// returns the text of every tool result, in TOOLS order.
fn run_once(root: &Path, cache: &Path) -> Vec<String> {
    let mut requests = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"load_project","arguments":{{"root":{}}}}}}}"#,
            serde_json::to_string(root.to_str().unwrap()).unwrap()
        ),
    ];
    for (i, tool) in TOOLS.iter().enumerate() {
        requests.push(format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"{tool}","arguments":{{"format":"json"}}}}}}"#,
            i + 3
        ));
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .env("CORTEX_CACHE_DIR", cache)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for r in &requests {
        writeln!(stdin, "{r}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut texts = Vec::new();
    for line in stdout.lines() {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        if v["id"].as_u64().is_some_and(|id| id >= 3) {
            assert_eq!(v["result"]["isError"], false, "{line}");
            texts.push(
                v["result"]["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            );
        }
    }
    texts
}

fn assert_stable(root: &Path, tag: &str) {
    let cache = std::env::temp_dir().join(format!("cortex_detproc_{}_{tag}", std::process::id()));
    let first = run_once(root, &cache);
    assert_eq!(first.len(), TOOLS.len());
    for (tool, text) in TOOLS.iter().zip(&first) {
        assert!(!text.is_empty(), "{tool} output is empty");
    }
    for run in 1..RUNS {
        let again = run_once(root, &cache);
        for (i, tool) in TOOLS.iter().enumerate() {
            assert_eq!(first[i], again[i], "{tool} differs on run {run}");
        }
    }
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn guard_fixture_output_is_identical_across_processes() {
    let root = PathBuf::from(format!("{}/fixtures/guard", env!("CARGO_MANIFEST_DIR")));
    assert_stable(&root, "guard");
}

// same-named defs in many files: candidate order decides resolution, so this
// is what exposes an unsorted Index.
#[test]
fn same_name_defs_output_is_identical_across_processes() {
    let root = std::env::temp_dir().join(format!("cortex_detproc_tree_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, text) in [
        ("a/util.py", "def helper(x):\n    return x\n"),
        ("b/util.py", "def helper(x):\n    return x + 1\n"),
        ("c/util.py", "def helper(x):\n    return x + 2\n"),
        ("d/util.py", "def helper(x):\n    return x + 3\n"),
        ("e/util.py", "def helper(x):\n    return x + 4\n"),
        ("main.py", "def run():\n    return helper(1) + helper(2)\n"),
        ("bad.py", "def broken():\n    return missing_fn()\n"),
    ] {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    assert_stable(&root, "tree");
    let _ = std::fs::remove_dir_all(&root);
}
