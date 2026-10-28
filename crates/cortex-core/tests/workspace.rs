// whole-program loading: the pure indexing policy and the bulk VFS load that
// makes resolution/find-usages see a complete program.
use cortex_core::{workspace, Engine};

#[test]
fn should_index_accepts_sources_and_skips_noise() {
    assert!(workspace::should_index("src/main.rs"));
    assert!(workspace::should_index("pkg/app.py"));
    assert!(workspace::should_index("a/b/c.ts"));
    // unknown extension.
    assert!(!workspace::should_index("README.md"));
    assert!(!workspace::should_index("Cargo.toml"));
    // ignored directories anywhere in the path.
    assert!(!workspace::should_index("target/debug/build.rs"));
    assert!(!workspace::should_index("app/node_modules/x/index.ts"));
    assert!(!workspace::should_index(".git/hooks/pre-commit.py"));
    // backslash paths normalize.
    assert!(!workspace::should_index("target\\debug\\x.rs"));
}

#[test]
fn should_index_skips_claude_directories() {
    // agent worktrees live under .claude and must never be indexed.
    assert!(!workspace::should_index(".claude/worktrees/x/app.py"));
    assert!(!workspace::should_index("svc/.claude/worktrees/a/b.py"));
    // backslash form normalizes.
    assert!(!workspace::should_index(".claude\\worktrees\\a.py"));
    // ordinary sources stay indexed.
    assert!(workspace::should_index("src/app.py"));
}

#[test]
fn load_files_indexes_a_whole_program_at_once() {
    let files = vec![
        (
            "a.rs".to_string(),
            "pub fn helper() -> i32 { 0 }\n".to_string(),
        ),
        (
            "b.rs".to_string(),
            "use crate::helper;\nfn run() -> i32 { helper() }\n".to_string(),
        ),
        // skipped: unknown extension.
        ("notes.md".to_string(), "# hi\n".to_string()),
    ];
    let mut engine = Engine::new();
    let loaded = engine.load_files(files);
    assert_eq!(loaded, 2, "only the two source files are indexed");

    // cross-file resolution works though neither file was opened by hand.
    let bf = engine.id_of("b.rs").unwrap();
    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == bf && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, engine.id_of("a.rs").unwrap());
}

#[test]
fn load_files_skips_already_loaded_paths() {
    let mut engine = Engine::new();
    engine.open("a.rs", "pub fn helper() -> i32 { 0 }\n");
    // a.rs is already open; only b.rs is new.
    let loaded = engine.load_files(vec![
        (
            "a.rs".to_string(),
            "pub fn helper() -> i32 { 0 }\n".to_string(),
        ),
        ("b.rs".to_string(), "fn run() -> i32 { 1 }\n".to_string()),
    ]);
    assert_eq!(loaded, 1);
}

#[test]
fn should_index_skips_tool_cache_directories() {
    // tool caches hold generated files, never project sources.
    let dirs = [
        ".pytest_cache",
        ".ruff_cache",
        ".tox",
        ".next",
        ".turbo",
        ".gradle",
        "coverage",
        ".cache",
    ];
    for dir in dirs {
        // as a top-level segment and nested under a package.
        for path in [format!("{dir}/x.py"), format!("pkg/{dir}/py/x.py")] {
            assert!(
                !workspace::should_index(&path),
                "{path} should not be indexed"
            );
        }
    }
}

#[test]
fn should_index_keeps_sources_whose_names_merely_resemble_ignored_ones() {
    // near-miss names of ignored dirs and files are ordinary sources.
    let paths = [
        "build_tools/run.py",
        "coverage_report.py",
        "src/coverage_report.py",
        "claude/app.py",
        "src/claude/app.py",
        "targets/a.rs",
        "node_modules_x/a.ts",
        "cache/x.py",
        "tox/x.py",
        "pytest_cache/x.py",
        "out_dir/x.py",
    ];
    for path in paths {
        assert!(workspace::should_index(path), "{path} should be indexed");
    }
}
