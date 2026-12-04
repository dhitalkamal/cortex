// save writes cortex's in-memory text of one file to disk. It refuses when
// the file changed on disk since cortex read it (someone else's edit would be
// lost) and when the file has no pending in-memory edit (no needless writes).
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

const LIB: &str = "pub fn helper() -> u8 {\n    1\n}\n\npub fn run() -> u8 {\n    helper()\n}\n";

// a fresh project directory per test: tests run in parallel
fn project() -> (Agent, PathBuf, u32) {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("cortex_save_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("Cargo.toml"), "[package]\nname = \"s\"\n").unwrap();
    fs::write(root.join("src/lib.rs"), LIB).unwrap();
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let file = agent
        .id_of(root.join("src/lib.rs").to_str().unwrap())
        .unwrap();
    (agent, root, file)
}

fn rename_helper(agent: &mut Agent, file: u32) {
    let at = LIB.find("helper").unwrap();
    assert!(agent.rename(file, at, "assist").applied);
}

#[test]
fn save_writes_the_in_memory_edit_to_disk() {
    let (mut agent, root, file) = project();
    rename_helper(&mut agent, file);
    assert_eq!(fs::read_to_string(root.join("src/lib.rs")).unwrap(), LIB);
    agent.save(file).unwrap();
    let disk = fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert_eq!(disk, agent.source(file));
    assert!(disk.contains("fn assist()") && disk.contains("    assist()\n"));
}

#[test]
fn a_second_save_with_nothing_new_is_refused() {
    let (mut agent, _root, file) = project();
    rename_helper(&mut agent, file);
    agent.save(file).unwrap();
    let err = agent.save(file).unwrap_err();
    assert!(err.contains("no unsaved"), "{err}");
}

#[test]
fn an_unedited_file_is_not_written() {
    let (mut agent, _root, file) = project();
    let err = agent.save(file).unwrap_err();
    assert!(err.contains("no unsaved"), "{err}");
}

#[test]
fn a_file_changed_on_disk_since_load_is_not_overwritten() {
    let (mut agent, root, file) = project();
    rename_helper(&mut agent, file);
    let theirs = "pub fn helper() -> u8 {\n    2\n}\n";
    fs::write(root.join("src/lib.rs"), theirs).unwrap();
    let err = agent.save(file).unwrap_err();
    assert!(err.contains("changed on disk"), "{err}");
    assert_eq!(fs::read_to_string(root.join("src/lib.rs")).unwrap(), theirs);
}

#[test]
fn reopening_from_disk_takes_the_new_version_as_the_baseline() {
    let (mut agent, root, file) = project();
    let theirs = "pub fn helper() -> u8 {\n    2\n}\n";
    fs::write(root.join("src/lib.rs"), theirs).unwrap();
    let path = root.join("src/lib.rs");
    let reopened = agent.open(path.to_str().unwrap(), theirs);
    assert_eq!(reopened, file);
    assert!(agent.rename(file, 7, "assist").applied);
    agent.save(file).unwrap();
    let disk = fs::read_to_string(&path).unwrap();
    assert!(
        disk.contains("fn assist()") && disk.contains("    2\n"),
        "{disk}"
    );
}

#[test]
fn a_file_cortex_never_read_from_disk_is_refused() {
    let mut agent = Agent::new();
    let file = agent.open("nowhere/m.rs", "fn f() {}\n");
    let err = agent.save(file).unwrap_err();
    assert!(err.contains("not read from disk"), "{err}");
}
