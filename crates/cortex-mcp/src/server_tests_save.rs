// the save tool writes one file's in-memory edits to disk, only for a file
// inside the loaded project, and says why when it will not.
use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

const LIB: &str = "pub fn helper() -> u8 {\n    1\n}\n\npub fn run() -> u8 {\n    helper()\n}\n";

fn temp_dir(tag: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("cortex_mcp_save_{tag}_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), LIB).unwrap();
    dir
}

fn loaded() -> (Server, PathBuf) {
    let root = temp_dir("proj");
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    (server, root)
}

fn rename(server: &mut Server, path: &str) {
    server
        .dispatch(
            "rename",
            &json!({ "path": path, "symbol": "helper", "new_name": "assist" }),
        )
        .unwrap();
}

#[test]
fn save_writes_a_renamed_file_and_names_it() {
    let (mut server, root) = loaded();
    rename(&mut server, "src/lib.rs");
    let out = server
        .dispatch("save", &json!({ "path": "src/lib.rs" }))
        .unwrap();
    assert_eq!(out, "saved src/lib.rs");
    let disk = fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert!(disk.contains("fn assist()"), "{disk}");
}

#[test]
fn save_reports_why_nothing_was_written() {
    let (mut server, _root) = loaded();
    let err = server
        .dispatch("save", &json!({ "path": "src/lib.rs" }))
        .unwrap_err();
    assert!(err.contains("no unsaved"), "{err}");
}

#[test]
fn save_refuses_a_file_outside_the_loaded_project() {
    let (mut server, _root) = loaded();
    let other = temp_dir("other");
    let path = other.join("src/lib.rs");
    let path = path.to_str().unwrap();
    server
        .dispatch("open_file", &json!({ "path": path, "text": LIB }))
        .unwrap();
    rename(&mut server, path);
    let err = server
        .dispatch("save", &json!({ "path": path }))
        .unwrap_err();
    assert!(err.contains("outside the loaded project"), "{err}");
    assert_eq!(fs::read_to_string(other.join("src/lib.rs")).unwrap(), LIB);
}

#[test]
fn save_needs_a_loaded_project() {
    let dir = temp_dir("noproj");
    let path = dir.join("src/lib.rs");
    let path = path.to_str().unwrap();
    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": path, "text": LIB }))
        .unwrap();
    rename(&mut server, path);
    let err = server
        .dispatch("save", &json!({ "path": path }))
        .unwrap_err();
    assert!(err.contains("load_project"), "{err}");
    assert_eq!(fs::read_to_string(&path).unwrap(), LIB);
}

#[test]
fn edit_results_point_to_save() {
    let (mut server, _root) = loaded();
    let out = server
        .dispatch(
            "rename",
            &json!({ "path": "src/lib.rs", "symbol": "helper", "new_name": "assist" }),
        )
        .unwrap();
    assert!(out.contains("save"), "{out}");
    let tools = tool_schemas();
    let save = tools
        .iter()
        .find(|t| t["name"] == "save")
        .expect("save tool");
    assert_eq!(save["inputSchema"]["required"], json!(["path"]));
}
