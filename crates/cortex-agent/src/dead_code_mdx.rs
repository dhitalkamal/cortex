//! Files imported from `.mdx` content. The engine does not load mdx, so the
//! relative imports of every `.mdx` under the roots are read from disk and
//! resolved against the loaded files: an imported file is alive and its
//! exports are used by the page that renders them.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use cortex_core::FileId;

use crate::agent::Agent;
use crate::dead_code_reexports::resolve;

/// Loaded files some `.mdx` file imports through a relative specifier.
pub(crate) fn mdx_imported_files(agent: &Agent) -> BTreeSet<FileId> {
    let mut mdx = Vec::new();
    for r in &agent.roots {
        collect(Path::new(r), &mut mdx);
    }
    mdx.sort();
    if mdx.is_empty() {
        return BTreeSet::new();
    }
    let ids: HashMap<String, FileId> = agent
        .engine
        .open_files()
        .into_iter()
        .filter_map(|f| agent.engine.path_of(f).map(|p| (p, f)))
        .collect();
    let mut out = BTreeSet::new();
    for (path, text) in &mdx {
        for spec in import_specifiers(text) {
            if let Some(t) = resolve(path, &spec, |t| ids.contains_key(t)) {
                out.insert(ids[&t]);
            }
        }
    }
    out
}

// (path, text) of every .mdx under dir, skipping hidden and ignored dirs
fn collect(dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if !name.starts_with('.')
                && !cortex_core::workspace::IGNORED_DIRS.contains(&name.as_ref())
            {
                collect(&path, out);
            }
        } else if name.ends_with(".mdx") {
            if let (Some(p), Ok(text)) = (path.to_str(), std::fs::read_to_string(&path)) {
                out.push((p.to_string(), text));
            }
        }
    }
}

// the quoted module of each `import ... from '<spec>'` and `import '<spec>'`
// line; a multi-line import is caught on its `} from '<spec>'` line
fn import_specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let after_from = || line.rfind(" from ").and_then(|i| line.get(i + 6..));
        let tail = if line.starts_with("import") {
            after_from().or_else(|| line.strip_prefix("import"))
        } else if line.starts_with('}') {
            after_from()
        } else {
            None
        };
        let Some(tail) = tail.map(str::trim_start) else {
            continue;
        };
        let mut chars = tail.chars();
        if let Some(q) = chars.next().filter(|c| *c == '\'' || *c == '"') {
            out.push(chars.take_while(|c| *c != q).collect());
        }
    }
    out
}
