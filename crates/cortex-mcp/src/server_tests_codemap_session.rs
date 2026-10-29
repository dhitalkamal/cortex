// tests for live session consistency: codemap rebuilds the engine when the
// project changed on disk, but files opened by hand must stay addressable.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-cmsess-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    std::fs::write(root.join(rel), text).unwrap();
}

fn call(server: &mut Server, tool: &str, args: Value) -> String {
    server.dispatch(tool, &args).unwrap()
}

const A_PY: &str = "def helper():\n    return 1\n";
const B_PY: &str = "from a import helper\n\ndef run():\n    return helper()\n";
// in-memory edit of b.py: one more caller of helper
const B_EDIT: &str = "from a import helper\n\ndef run():\n    return helper()\n\ndef run_twice():\n    return helper() + helper()\n";

// loaded server with a codemap already written, plus the project root
fn session(tag: &str) -> (Server, std::path::PathBuf) {
    let root = scratch(&format!("{tag}-root"));
    put(&root, "a.py", A_PY);
    put(&root, "b.py", B_PY);
    let cache = scratch(&format!("{tag}-cache"));
    let mut server = Server::new().with_cache_dir(cache);
    call(
        &mut server,
        "load_project",
        json!({ "root": root.to_str().unwrap() }),
    );
    call(&mut server, "codemap", json!({}));
    (server, root)
}

// navigation results for one path, as a comparable snapshot (no outline)
fn snapshot(server: &mut Server, path: &str, symbol: &str) -> Vec<String> {
    let args = json!({ "path": path, "symbol": symbol });
    vec![
        call(server, "goto_definition", args.clone()),
        call(server, "find_usages", args.clone()),
        call(server, "context", args),
        call(server, "source", json!({ "path": path })),
    ]
}

#[test]
fn hand_edited_project_file_survives_codemap_regeneration() {
    let (mut server, root) = session("edit");
    let a = root.join("a.py").to_str().unwrap().to_string();
    let b = root.join("b.py").to_str().unwrap().to_string();
    call(
        &mut server,
        "open_file",
        json!({ "path": b, "text": B_EDIT }),
    );
    let before = snapshot(&mut server, &a, "helper");
    let before_b = snapshot(&mut server, &b, "run_twice");
    assert_eq!(before_b[3], B_EDIT);

    // an unrelated file changes on disk, so the next codemap regenerates
    put(&root, "c.py", "def other():\n    return 3\n");
    call(&mut server, "codemap", json!({}));

    assert_eq!(snapshot(&mut server, &b, "run_twice"), before_b);
    assert_eq!(snapshot(&mut server, &a, "helper"), before);
}

#[test]
fn in_memory_only_file_survives_codemap_regeneration() {
    let (mut server, root) = session("mem");
    let path = "scratch_only.py".to_string();
    let text = "def ghost():\n    return 9\n\ndef haunt():\n    return ghost()\n";
    call(
        &mut server,
        "open_file",
        json!({ "path": path, "text": text }),
    );
    let before = snapshot(&mut server, &path, "ghost");
    assert_eq!(before[3], text);

    put(&root, "c.py", "def other():\n    return 3\n");
    call(&mut server, "codemap", json!({}));

    assert_eq!(snapshot(&mut server, &path, "ghost"), before);
}

#[test]
fn project_files_keep_correct_results_after_codemap_regeneration() {
    let (mut server, root) = session("ids");
    let a = root.join("a.py").to_str().unwrap().to_string();
    let b = root.join("b.py").to_str().unwrap().to_string();
    // a hand-open outside the project shifts ids in the old engine
    let zz = "def zz():\n    return 0\n";
    call(
        &mut server,
        "open_file",
        json!({ "path": "zz_first.py", "text": zz }),
    );
    let before_a = snapshot(&mut server, &a, "helper");
    let before_b = snapshot(&mut server, &b, "run");

    put(&root, "c.py", "def other():\n    return 3\n");
    call(&mut server, "codemap", json!({}));

    assert_eq!(snapshot(&mut server, &a, "helper"), before_a);
    assert_eq!(snapshot(&mut server, &b, "run"), before_b);
    assert_eq!(
        call(&mut server, "source", json!({ "path": "zz_first.py" })),
        zz
    );
}
