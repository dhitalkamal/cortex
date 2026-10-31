//! commit lookup for the build script, std only and never panicking.
use std::path::{Path, PathBuf};
use std::process::Command;

const UNKNOWN: &str = "unknown";

/// short commit of HEAD for the repo containing `dir`, or "unknown".
pub fn short_commit(dir: &Path) -> String {
    short_commit_with(dir, "git")
}

/// like `short_commit` but with an explicit git program, so a missing git is testable.
/// output is only accepted as non-empty lowercase hex of at most 40 chars.
pub fn short_commit_with(dir: &Path, git: &str) -> String {
    let out = Command::new(git)
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--short", "HEAD"])
        .output();
    let Ok(out) = out else {
        return UNKNOWN.to_string();
    };
    if !out.status.success() {
        return UNKNOWN.to_string();
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let valid = !text.is_empty()
        && text.len() <= 40
        && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    if valid {
        text
    } else {
        UNKNOWN.to_string()
    }
}

/// the git dir for `dir` or the nearest ancestor with a `.git`.
/// a `.git` file (linked worktree) is followed to its `gitdir:` target.
pub fn git_dir(dir: &Path) -> Option<PathBuf> {
    for base in dir.ancestors() {
        let dot_git = base.join(".git");
        if dot_git.is_dir() {
            return Some(dot_git);
        }
        if dot_git.is_file() {
            let text = std::fs::read_to_string(&dot_git).ok()?;
            let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?;
            let target = target.trim();
            if target.is_empty() {
                return None;
            }
            // a relative target is relative to the dir holding the .git file
            let path = base.join(target);
            return path.is_dir().then_some(path);
        }
    }
    None
}

/// files whose change can move HEAD: the git dir's HEAD, the branch ref file and
/// packed-refs in the common dir. empty outside a repo.
pub fn rerun_paths(dir: &Path) -> Vec<PathBuf> {
    let Some(gd) = git_dir(dir) else {
        return Vec::new();
    };
    let mut paths = vec![gd.join("HEAD")];
    // a linked worktree keeps refs in the common dir named by `commondir`
    let common = match std::fs::read_to_string(gd.join("commondir")) {
        Ok(text) if !text.trim().is_empty() => gd.join(text.trim()),
        _ => gd.clone(),
    };
    if let Ok(head) = std::fs::read_to_string(gd.join("HEAD")) {
        if let Some(r) = head.trim().strip_prefix("ref:") {
            let r = r.trim();
            if !r.is_empty() {
                paths.push(common.join(r));
            }
        }
    }
    paths.push(common.join("packed-refs"));
    paths
}
