//! Directory-module map of a loaded project: per module file count, the
//! most-used definitions, and the other modules it depends on.

use std::collections::{BTreeMap, BTreeSet};

use crate::agent::Agent;

/// Hard cap on the map text, in chars.
pub const MAX_CHARS: usize = 8000;

pub(crate) const TOP_DEFS: usize = 3;

// one directory module, collected before rendering
#[derive(Default)]
pub(crate) struct Module {
    pub(crate) files: usize,
    pub(crate) defs: Vec<(String, usize)>,
    pub(crate) deps: BTreeSet<String>,
    // direct child dir names, set only when child modules were rolled in
    pub(crate) contains: Vec<String>,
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
    pub(crate) fn modules(&self, root: &str) -> BTreeMap<String, Module> {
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

    /// Directory-module map of the loaded project, always within MAX_CHARS.
    /// When the full list does not fit, deep low-importance modules are rolled
    /// up into their parent directory (see codemap_rollup).
    pub fn codemap(&self, root: &str) -> String {
        crate::codemap_rollup::fit(self.modules(root), MAX_CHARS)
    }
}

// most dependencies listed per module before the "(N more)" suffix
const MAX_DEPS: usize = 5;

// most child dirs listed on a contains line before the "(N more)" suffix
const MAX_CONTAINS: usize = 60;

// one module as four lines (five when rolled into), showing at most `top_defs` definitions
pub(crate) fn render_module(name: &str, m: &Module, top_defs: usize) -> String {
    let mut defs = m.defs.clone();
    // most used first, name breaks ties so output is deterministic
    defs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top: Vec<String> = defs
        .iter()
        .take(top_defs)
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
        let shown: Vec<&str> = m.deps.iter().take(MAX_DEPS).map(String::as_str).collect();
        let mut line = shown.join(", ");
        // name the dropped remainder so the cap is not silent
        if m.deps.len() > MAX_DEPS {
            line.push_str(&format!(" ({} more)", m.deps.len() - MAX_DEPS));
        }
        line
    };
    let contains = contains_line(m);
    format!(
        "module {name}\nfiles: {}\ntop defs: {top}\ndepends on: {deps}\n{contains}",
        m.files
    )
}

// the `contains: ...` line (with newline) for a rolled-up module, empty when
// nothing was rolled into it; capped at MAX_CONTAINS names
pub(crate) fn contains_line(m: &Module) -> String {
    if m.contains.is_empty() {
        return String::new();
    }
    // sorted so the cut at the cap is deterministic
    let mut kids: Vec<&str> = m.contains.iter().map(String::as_str).collect();
    kids.sort_unstable();
    let mut line = kids
        .iter()
        .take(MAX_CONTAINS)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    if kids.len() > MAX_CONTAINS {
        line.push_str(&format!(" ({} more)", kids.len() - MAX_CONTAINS));
    }
    format!("contains: {line}\n")
}
