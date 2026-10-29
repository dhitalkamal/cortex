//! Directory-module map of a loaded project: per module file count, the
//! most-used definitions, and the other modules it depends on.

use std::collections::{BTreeMap, BTreeSet};

use crate::agent::Agent;

/// Hard cap on the map text, in chars.
pub const MAX_CHARS: usize = 8000;

const TOP_DEFS: usize = 3;

// one directory module, collected before rendering
#[derive(Default)]
struct Module {
    files: usize,
    defs: Vec<(String, usize)>,
    deps: BTreeSet<String>,
}

// path relative to root with `/` separators, None when outside the root
fn rel_path<'a>(root: &str, path: &'a str) -> Option<&'a str> {
    let root = root.trim_end_matches('/');
    path.strip_prefix(root)?.strip_prefix('/')
}

// directory of a relative path, "." for files at the root
fn module_of(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => ".".to_string(),
    }
}

impl Agent {
    // modules keyed by directory, sorted by the BTreeMap
    fn modules(&self, root: &str) -> BTreeMap<String, Module> {
        let mut mods: BTreeMap<String, Module> = BTreeMap::new();
        for f in self.overview().files {
            let Some(rel) = rel_path(root, &f.path) else {
                continue;
            };
            let name = module_of(rel);
            let m = mods.entry(name.clone()).or_default();
            m.files += 1;
            for dep in &f.depends_on {
                if let Some(d) = rel_path(root, dep) {
                    let dm = module_of(d);
                    if dm != name {
                        m.deps.insert(dm);
                    }
                }
            }
        }
        for d in self.outline() {
            if let Some(rel) = rel_path(root, &d.location.path) {
                if let Some(m) = mods.get_mut(&module_of(rel)) {
                    m.defs.push((d.name, d.usage_count));
                }
            }
        }
        mods
    }

    /// Module and file counts of the project under `root`, as (modules, files).
    pub fn codemap_counts(&self, root: &str) -> (usize, usize) {
        let mods = self.modules(root);
        (mods.len(), mods.values().map(|m| m.files).sum())
    }

    /// Directory-module map of the loaded project, capped at 8000 chars. When
    /// the cap bites, whole lines are kept and a final `[truncated` line says so.
    pub fn codemap(&self, root: &str) -> String {
        let mut lines = Vec::new();
        for (name, m) in self.modules(root) {
            let mut defs = m.defs;
            // most used first, name breaks ties so output is deterministic
            defs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let top: Vec<String> = defs
                .iter()
                .take(TOP_DEFS)
                .map(|(n, c)| format!("{n} ({c})"))
                .collect();
            let top = if top.is_empty() {
                "none".to_string()
            } else {
                top.join(", ")
            };
            let deps = if m.deps.is_empty() {
                "none".to_string()
            } else {
                m.deps.into_iter().collect::<Vec<_>>().join(", ")
            };
            lines.push(format!("module {name}"));
            lines.push(format!("files: {}", m.files));
            lines.push(format!("top defs: {top}"));
            lines.push(format!("depends on: {deps}"));
        }
        cap(lines)
    }
}

// join lines, dropping trailing ones until the text plus the marker fits
fn cap(lines: Vec<String>) -> String {
    let total: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    if total <= MAX_CHARS {
        return lines.iter().map(|l| format!("{l}\n")).collect();
    }
    let marker = "[truncated: map exceeds 8000 chars]\n";
    let budget = MAX_CHARS - marker.chars().count();
    let mut out = String::new();
    let mut used = 0;
    for l in &lines {
        let n = l.chars().count() + 1;
        if used + n > budget {
            break;
        }
        out.push_str(l);
        out.push('\n');
        used += n;
    }
    out.push_str(marker);
    out
}
