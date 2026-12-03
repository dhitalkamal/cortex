//! Project file discovery for Agent::load_project.

use cortex_core::gitignore::Gitignore;

// one .gitignore plus the dir that owns it, as a root-relative prefix
// ("" for the root, `/` separated, no trailing slash)
struct Owned {
    prefix: String,
    ignore: Gitignore,
}

/// Collect indexable source files under `root` as (path, text), skipping
/// ignored dirs, dot directories, and anything a .gitignore matches. Each
/// .gitignore (root or nested) applies to its own subtree, with patterns
/// matched against the path relative to the dir that owns it. Unreadable
/// entries are silently skipped - a project should load as much as it can.
pub fn collect_sources(root: &std::path::Path, out: &mut Vec<(String, String)>) {
    let mut stack = Vec::new();
    // sort only what this call added, so read_dir order never leaks out
    let start = out.len();
    walk(root, "", &mut stack, out);
    sort_sources(root, &mut out[start..]);
}

/// Sort sources by path relative to `root`, `/` separated, in plain string
/// order. Makes results independent of read_dir order.
fn sort_sources(root: &std::path::Path, out: &mut [(String, String)]) {
    let key = |p: &str| {
        let rel = std::path::Path::new(p)
            .strip_prefix(root)
            .unwrap_or(std::path::Path::new(p));
        rel.to_string_lossy().replace('\\', "/")
    };
    out.sort_by_cached_key(|(p, _)| key(p));
}

// rel is dir's path relative to the root ("" at the root), `/` separated.
// stack holds the .gitignore files of this dir and its ancestors.
// ignored directories are pruned before descending.
fn walk(dir: &std::path::Path, rel: &str, stack: &mut Vec<Owned>, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    // read this dir's .gitignore on entry, drop it again on exit
    let pushed = match std::fs::read_to_string(dir.join(".gitignore")) {
        Ok(text) => {
            stack.push(Owned {
                prefix: rel.to_string(),
                ignore: Gitignore::parse(&text),
            });
            true
        }
        Err(_) => false,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let child = if rel.is_empty() {
            name.to_string()
        } else {
            format!("{rel}/{name}")
        };
        let is_dir = path.is_dir();
        if is_ignored(stack, &child, is_dir) {
            continue;
        }
        if is_dir {
            if !name.starts_with('.')
                && !cortex_core::workspace::IGNORED_DIRS.contains(&name.as_ref())
            {
                walk(&path, &child, stack, out);
            }
        } else if let Some(p) = path.to_str() {
            // package.json (test runner), tsconfig and jsconfig files (path
            // aliases and their bases), go.mod and Cargo.toml (module and
            // crate names) are not source but configure how names resolve
            if cortex_core::workspace::should_index(&child)
                || name == "package.json"
                || is_ts_config(&name)
                || name == "go.mod"
                || name == "Cargo.toml"
            {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.push((p.to_string(), text));
                }
            }
        }
    }
    if pushed {
        stack.pop();
    }
}

// ignored when any owning .gitignore matches the path relative to its dir
fn is_ignored(stack: &[Owned], child: &str, is_dir: bool) -> bool {
    stack.iter().any(|o| {
        let sub = if o.prefix.is_empty() {
            Some(child)
        } else {
            child
                .strip_prefix(o.prefix.as_str())
                .and_then(|s| s.strip_prefix('/'))
        };
        sub.is_some_and(|s| o.ignore.matches(s, is_dir))
    })
}

/// tsconfig.json, jsconfig.json and named bases like tsconfig.base.json.
fn is_ts_config(name: &str) -> bool {
    (name.starts_with("tsconfig") || name.starts_with("jsconfig")) && name.ends_with(".json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> (String, String) {
        (path.to_string(), format!("# {path}\n"))
    }

    #[test]
    fn sort_sources_orders_by_root_relative_path() {
        let root = std::path::Path::new("/r");
        let mut out: Vec<(String, String)> = [
            "/r/util/x.py",
            "/r/c/x.py",
            "/r/bad/x.py",
            "/r/a/x.py",
            "/r/a.py",
            "/r/b/x.py",
        ]
        .iter()
        .map(|p| entry(p))
        .collect();

        sort_sources(root, &mut out);

        // plain string order of the full relative path: "a.py" < "a/x.py"
        // ('.' is 0x2e, '/' is 0x2f) and "b/x.py" < "bad/x.py" ('/' < 'a')
        let expected: Vec<(String, String)> = [
            "/r/a.py",
            "/r/a/x.py",
            "/r/b/x.py",
            "/r/bad/x.py",
            "/r/c/x.py",
            "/r/util/x.py",
        ]
        .iter()
        .map(|p| entry(p))
        .collect();
        assert_eq!(out, expected);
    }
}
