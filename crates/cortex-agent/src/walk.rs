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
    walk(root, "", &mut stack, out);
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
            if cortex_core::workspace::should_index(&child) {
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
