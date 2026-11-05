//! Pinned benchmark repo manifest and clone cache.
//!
//! Repos are fetched at an exact sha so a baseline means the same code on every
//! machine. Checkouts are only ever read; nothing in them is built or run, and
//! git hooks are pointed at /dev/null so a fetch cannot execute anything.

use serde::Deserialize;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Deserialize)]
pub struct Repo {
    pub name: String,
    pub url: String,
    pub sha: String,
    pub lang: String,
}

pub fn parse_manifest(json: &str) -> Result<Vec<Repo>, String> {
    let repos: Vec<Repo> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    for r in &repos {
        // the name becomes a directory under the cache, keep it boring
        let name_ok = !r.name.is_empty()
            && r.name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !name_ok {
            return Err(format!("bad name {:?}", r.name));
        }
        let sha_ok = r.sha.len() == 40 && r.sha.chars().all(|c| c.is_ascii_hexdigit());
        if !sha_ok {
            return Err(format!("{}: sha must be a full 40-char hex commit", r.name));
        }
        if !seen.insert(r.name.as_str()) {
            return Err(format!("duplicate repo name {}", r.name));
        }
    }
    Ok(repos)
}

/// $CORTEX_BENCH_CACHE, else ~/.cache/cortex-bench.
pub fn cache_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("CORTEX_BENCH_CACHE") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".cache/cortex-bench")
}

fn git(dir: &Path, args: &[&str]) -> io::Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A checkout of `repo` at its pinned sha under `cache`, fetched on first use.
/// The directory name carries the sha, so bumping a pin never reuses stale code.
pub fn ensure_checkout(repo: &Repo, cache: &Path) -> io::Result<PathBuf> {
    let dir = cache.join(format!("{}-{}", repo.name, &repo.sha[..12]));
    if dir.join(".git").exists() && git(&dir, &["rev-parse", "HEAD"])? == repo.sha {
        return Ok(dir);
    }
    // a half-finished earlier fetch: start clean rather than repair it
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    let fetched = (|| {
        git(&dir, &["init", "-q"])?;
        git(&dir, &["fetch", "-q", "--depth", "1", &repo.url, &repo.sha])?;
        git(&dir, &["checkout", "-q", "--detach", "FETCH_HEAD"])?;
        let head = git(&dir, &["rev-parse", "HEAD"])?;
        if head != repo.sha {
            return Err(io::Error::other(format!("{}: got {head}", repo.name)));
        }
        Ok(())
    })();
    if let Err(e) = fetched {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}
