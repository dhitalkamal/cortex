// tests for the build-script commit logic (build_support.rs) and the --version integration.
#[path = "../../build_support.rs"]
#[allow(dead_code)]
mod build_support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use build_support::{git_dir, rerun_paths, short_commit, short_commit_with};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cortex-build-commit-{}-{}-{tag}",
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn repo(tag: &str) -> PathBuf {
    let dir = temp_dir(tag);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "first"]);
    dir
}

fn worktree(tag: &str) -> (PathBuf, PathBuf) {
    let main = repo(tag);
    let wt = temp_dir(&format!("{tag}-wt")).join("linked");
    git(
        &main,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "wt"],
    );
    (main, wt)
}

fn canon(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths
        .into_iter()
        .map(|p| p.canonicalize().unwrap_or(p))
        .collect()
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

#[test]
fn short_commit_is_unknown_outside_a_git_repo() {
    let dir = temp_dir("nogit");
    assert_eq!(short_commit(&dir), "unknown");
}

#[test]
fn short_commit_with_missing_git_program_is_unknown() {
    let dir = repo("nogitprog");
    assert_eq!(
        short_commit_with(&dir, "definitely-not-a-real-git-program"),
        "unknown"
    );
}

#[test]
fn short_commit_matches_git_rev_parse_short_head_and_is_hex() {
    let dir = repo("shortcommit");
    let expected = git(&dir, &["rev-parse", "--short", "HEAD"]);
    let got = short_commit(&dir);
    assert!(is_hex(&got), "not hex: {got:?}");
    assert_eq!(got, expected);
}

#[test]
fn git_dir_of_a_normal_repo_is_its_dot_git_directory() {
    let dir = repo("gitdir");
    let got = git_dir(&dir).expect("git dir for a repo");
    assert_eq!(got.canonicalize().unwrap(), dir.join(".git"));
}

#[test]
fn git_dir_of_a_linked_worktree_is_its_private_git_dir() {
    let (main, wt) = worktree("gitdirwt");
    assert!(wt.join(".git").is_file());
    let got = git_dir(&wt).expect("git dir for a worktree");
    assert!(got.join("HEAD").is_file(), "no HEAD in {got:?}");
    let got = got.canonicalize().unwrap();
    assert!(
        got.starts_with(main.join(".git").join("worktrees")),
        "not a private worktree dir: {got:?}"
    );
}

#[test]
fn rerun_paths_of_a_repo_include_head_and_the_branch_ref_file() {
    let dir = repo("rerun");
    let got = canon(rerun_paths(&dir));
    let gd = dir.join(".git");
    assert!(got.contains(&gd.join("HEAD")), "{got:?}");
    assert!(
        got.contains(&gd.join("refs").join("heads").join("main")),
        "{got:?}"
    );
}

#[test]
fn rerun_paths_of_a_linked_worktree_include_its_head_and_the_common_dir_ref_file() {
    let (main, wt) = worktree("rerunwt");
    let got = canon(rerun_paths(&wt));
    let private = git_dir(&wt).expect("worktree git dir");
    let private = private.canonicalize().unwrap();
    assert!(got.contains(&private.join("HEAD")), "{got:?}");
    let ref_file = main.join(".git").join("refs").join("heads").join("wt");
    assert!(got.contains(&ref_file), "{got:?}");
}

#[test]
fn rerun_paths_are_empty_outside_a_git_repo() {
    let dir = temp_dir("rerun-nogit");
    assert_eq!(rerun_paths(&dir), Vec::<PathBuf>::new());
}

#[test]
fn version_flag_reports_the_commit_this_binary_was_built_from() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(manifest)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let expected = String::from_utf8(out.stdout).unwrap().trim().to_string();
    let run = Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .arg("--version")
        .output()
        .unwrap();
    let line = String::from_utf8(run.stdout).unwrap();
    let want = format!("cortex-mcp {} ({expected})\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(line, want);
}
