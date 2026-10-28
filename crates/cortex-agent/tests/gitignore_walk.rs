// the project walk honors the root .gitignore for common forms: bare names,
// trailing-slash dirs, root-anchored paths, simple globs, comments and blanks.
// negation is out of scope. each test builds a real temp tree and loads it.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// a unique temp directory for this test run, cleaned up by each test.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_gi_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

// true when the walk indexed the file at root/rel.
fn indexed(agent: &Agent, root: &Path, rel: &str) -> bool {
    agent.id_of(root.join(rel).to_str().unwrap()).is_some()
}

fn load(root: &Path) -> (Agent, usize) {
    let mut agent = Agent::new();
    let n = agent.load_project(root.to_str().unwrap());
    (agent, n)
}

#[test]
fn bare_name_ignores_file_and_dir_at_any_depth() {
    let root = temp_root("bare");
    write(&root, ".gitignore", "gen.py\nscratch\n");
    write(&root, "keep.py", "x = 1\n");
    write(&root, "gen.py", "x = 2\n");
    write(&root, "sub/gen.py", "x = 3\n");
    write(&root, "scratch/a.py", "x = 4\n");
    write(&root, "sub/scratch/b.py", "x = 5\n");
    write(&root, "sub/keep2.py", "x = 6\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(indexed(&agent, &root, "keep.py"));
    assert!(indexed(&agent, &root, "sub/keep2.py"));
    assert!(!indexed(&agent, &root, "gen.py"));
    assert!(!indexed(&agent, &root, "sub/gen.py"));
    assert!(!indexed(&agent, &root, "scratch/a.py"));
    assert!(!indexed(&agent, &root, "sub/scratch/b.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn trailing_slash_matches_directories_at_any_depth() {
    let root = temp_root("dironly");
    write(&root, ".gitignore", "out_dir/\n");
    write(&root, "out_dir/a.py", "x = 1\n");
    write(&root, "sub/out_dir/b.py", "x = 2\n");
    write(&root, "pkg/real.py", "x = 3\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 1);
    assert!(!indexed(&agent, &root, "out_dir/a.py"));
    assert!(!indexed(&agent, &root, "sub/out_dir/b.py"));
    assert!(indexed(&agent, &root, "pkg/real.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn trailing_slash_does_not_ignore_a_file_with_that_name() {
    let root = temp_root("filenamed");
    write(&root, ".gitignore", "tool.py/\n");
    // tool.py is a regular file at the root, so the dir-only rule must not hit
    // it; a directory of the same name deeper down is ignored.
    write(&root, "tool.py", "x = 1\n");
    write(&root, "sub/tool.py/inner.py", "x = 2\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 1);
    assert!(indexed(&agent, &root, "tool.py"));
    assert!(!indexed(&agent, &root, "sub/tool.py/inner.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn leading_slash_anchors_to_root_only() {
    let root = temp_root("anchored");
    write(&root, ".gitignore", "/local\n/top.py\n");
    write(&root, "local/a.py", "x = 1\n");
    write(&root, "sub/local/b.py", "x = 2\n");
    write(&root, "top.py", "x = 3\n");
    write(&root, "sub/top.py", "x = 4\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(!indexed(&agent, &root, "local/a.py"));
    assert!(indexed(&agent, &root, "sub/local/b.py"));
    assert!(!indexed(&agent, &root, "top.py"));
    assert!(indexed(&agent, &root, "sub/top.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn simple_glob_ignores_matching_files_at_any_depth() {
    let root = temp_root("glob");
    write(&root, ".gitignore", "*_gen.py\n");
    write(&root, "a_gen.py", "x = 1\n");
    write(&root, "sub/b_gen.py", "x = 2\n");
    write(&root, "a.py", "x = 3\n");
    write(&root, "sub/gen.py", "x = 4\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(!indexed(&agent, &root, "a_gen.py"));
    assert!(!indexed(&agent, &root, "sub/b_gen.py"));
    assert!(indexed(&agent, &root, "a.py"));
    assert!(indexed(&agent, &root, "sub/gen.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn blank_and_comment_lines_are_ignored() {
    let root = temp_root("comments");
    write(
        &root,
        ".gitignore",
        "# keep.py\n\n   \n# another comment\nreal_gen.py\n",
    );
    write(&root, "keep.py", "x = 1\n");
    write(&root, "real_gen.py", "x = 2\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 1);
    assert!(indexed(&agent, &root, "keep.py"));
    assert!(!indexed(&agent, &root, "real_gen.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn project_without_gitignore_loads_everything() {
    let root = temp_root("nogi");
    write(&root, "a.py", "x = 1\n");
    write(&root, "sub/b.py", "x = 2\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(indexed(&agent, &root, "a.py"));
    assert!(indexed(&agent, &root, "sub/b.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn root_inside_an_ignored_named_dir_still_loads() {
    let base = temp_root("underbuild");
    let root = base.join("build").join("proj");
    write(&root, "a.py", "x = 1\n");
    write(&root, "sub/b.py", "x = 2\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(indexed(&agent, &root, "a.py"));
    assert!(indexed(&agent, &root, "sub/b.py"));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn root_inside_a_dot_claude_dir_still_loads() {
    let base = temp_root("underclaude");
    let root = base.join(".claude").join("proj");
    write(&root, "a.py", "x = 1\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 1);
    assert!(indexed(&agent, &root, "a.py"));
    let _ = fs::remove_dir_all(&base);
}

// nested .gitignore files: patterns are relative to the directory that holds
// the file and apply only to that subtree.

#[test]
fn nested_bare_name_matches_below_its_dir_only() {
    let root = temp_root("nested_bare");
    write(&root, "sub/.gitignore", "gen.py\nscratch\n");
    write(&root, "gen.py", "x = 1\n");
    write(&root, "other/gen.py", "x = 2\n");
    write(&root, "sub/gen.py", "x = 3\n");
    write(&root, "sub/deep/gen.py", "x = 4\n");
    write(&root, "sub/scratch/a.py", "x = 5\n");
    write(&root, "sub/deep/scratch/b.py", "x = 6\n");
    write(&root, "sub/keep.py", "x = 7\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 3);
    assert!(indexed(&agent, &root, "gen.py"));
    assert!(indexed(&agent, &root, "other/gen.py"));
    assert!(indexed(&agent, &root, "sub/keep.py"));
    assert!(!indexed(&agent, &root, "sub/gen.py"));
    assert!(!indexed(&agent, &root, "sub/deep/gen.py"));
    assert!(!indexed(&agent, &root, "sub/scratch/a.py"));
    assert!(!indexed(&agent, &root, "sub/deep/scratch/b.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn nested_leading_slash_anchors_to_its_dir() {
    let root = temp_root("nested_anchored");
    write(&root, "sub/.gitignore", "/gen.py\n");
    write(&root, "sub/gen.py", "x = 1\n");
    write(&root, "sub/deep/gen.py", "x = 2\n");
    write(&root, "other/gen.py", "x = 3\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(!indexed(&agent, &root, "sub/gen.py"));
    assert!(indexed(&agent, &root, "sub/deep/gen.py"));
    assert!(indexed(&agent, &root, "other/gen.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn nested_trailing_slash_dir_applies_within_its_subtree() {
    let root = temp_root("nested_dironly");
    write(&root, "sub/.gitignore", "out_dir/\n");
    write(&root, "sub/out_dir/a.py", "x = 1\n");
    write(&root, "sub/deep/out_dir/b.py", "x = 2\n");
    write(&root, "other/out_dir/c.py", "x = 3\n");
    write(&root, "sub/keep.py", "x = 4\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(!indexed(&agent, &root, "sub/out_dir/a.py"));
    assert!(!indexed(&agent, &root, "sub/deep/out_dir/b.py"));
    assert!(indexed(&agent, &root, "other/out_dir/c.py"));
    assert!(indexed(&agent, &root, "sub/keep.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn nested_glob_applies_within_its_subtree() {
    let root = temp_root("nested_glob");
    write(&root, "sub/.gitignore", "*_gen.py\n");
    write(&root, "sub/a_gen.py", "x = 1\n");
    write(&root, "sub/deep/b_gen.py", "x = 2\n");
    write(&root, "other/c_gen.py", "x = 3\n");
    write(&root, "d_gen.py", "x = 4\n");
    write(&root, "sub/ok.py", "x = 5\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 3);
    assert!(!indexed(&agent, &root, "sub/a_gen.py"));
    assert!(!indexed(&agent, &root, "sub/deep/b_gen.py"));
    assert!(indexed(&agent, &root, "other/c_gen.py"));
    assert!(indexed(&agent, &root, "d_gen.py"));
    assert!(indexed(&agent, &root, "sub/ok.py"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn nested_file_does_not_affect_siblings_and_root_still_applies() {
    let root = temp_root("nested_sibling");
    write(&root, ".gitignore", "root_gen.py\n");
    write(&root, "sub/.gitignore", "sub_gen.py\n");
    write(&root, "sub/root_gen.py", "x = 1\n");
    write(&root, "sub/sub_gen.py", "x = 2\n");
    write(&root, "other/root_gen.py", "x = 3\n");
    write(&root, "other/sub_gen.py", "x = 4\n");
    write(&root, "other/keep.py", "x = 5\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 2);
    assert!(!indexed(&agent, &root, "sub/root_gen.py"));
    assert!(!indexed(&agent, &root, "sub/sub_gen.py"));
    assert!(!indexed(&agent, &root, "other/root_gen.py"));
    assert!(indexed(&agent, &root, "other/sub_gen.py"));
    assert!(indexed(&agent, &root, "other/keep.py"));
    let _ = fs::remove_dir_all(&root);
}

// guard: names that merely resemble ignored ones are still indexed, even when
// a gitignore with unrelated rules is present.
#[test]
fn lookalike_names_are_still_indexed() {
    let root = temp_root("lookalike");
    write(&root, ".gitignore", "*.log\nother_dir/\n");
    write(&root, "build_tools/run.py", "x = 1\n");
    write(&root, "coverage_report.py", "x = 2\n");
    write(&root, "claude/app.py", "x = 3\n");

    let (agent, n) = load(&root);

    assert_eq!(n, 3);
    assert!(indexed(&agent, &root, "build_tools/run.py"));
    assert!(indexed(&agent, &root, "coverage_report.py"));
    assert!(indexed(&agent, &root, "claude/app.py"));
    let _ = fs::remove_dir_all(&root);
}
