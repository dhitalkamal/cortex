//! Fits a module map into a char limit by rolling the least important deepest
//! modules up into their parent directory, never dropping a top-level area.

use std::collections::{BTreeMap, BTreeSet};

use crate::codemap::{contains_line, render_module, Module, TOP_DEFS};

fn render_all(mods: &BTreeMap<String, Module>, top_defs: usize) -> String {
    mods.iter()
        .map(|(n, m)| render_module(n, m, top_defs))
        .collect()
}

// two lines per area, the last resort when even 0-def entries overflow
fn render_compact(mods: &BTreeMap<String, Module>) -> String {
    mods.iter()
        .map(|(n, m)| format!("module {n}\nfiles: {}\n{}", m.files, contains_line(m)))
        .collect()
}

// one line per area, denser than compact but still naming every area
fn render_dense(mods: &BTreeMap<String, Module>) -> String {
    mods.iter()
        .map(|(n, m)| format!("module {n} ({} files)\n{}", m.files, contains_line(m)))
        .collect()
}

// names only (plus contains lines), the densest form that lists every area
fn render_names(mods: &BTreeMap<String, Module>) -> String {
    mods.iter()
        .map(|(n, m)| format!("module {n}\n{}", contains_line(m)))
        .collect()
}

// one comma-separated list of area names, wrapped to short lines
fn render_areas(mods: &BTreeMap<String, Module>) -> String {
    let mut out = String::from("areas:");
    let mut line = out.len();
    for (i, n) in mods.keys().enumerate() {
        let sep = if i == 0 { " " } else { ", " };
        if line + sep.len() + n.len() > 100 {
            // wrap: keep the comma at the end of the previous line
            out.push_str(if i == 0 { "\n" } else { ",\n" });
            line = 0;
        } else {
            out.push_str(sep);
            line += sep.len();
        }
        out.push_str(n);
        line += n.len();
    }
    out.push('\n');
    out
}

// parent dir -> names of its direct child dirs
type Children = BTreeMap<String, BTreeSet<String>>;

// every ancestor path of every module counts, so dirs with no files of their
// own still appear; names are the last path segment only
fn child_names(mods: &BTreeMap<String, Module>) -> Children {
    let mut kids = Children::new();
    for name in mods.keys() {
        let mut path = name.as_str();
        while let Some(i) = path.rfind('/') {
            kids.entry(path[..i].to_string())
                .or_default()
                .insert(path[i + 1..].to_string());
            path = &path[..i];
        }
    }
    kids
}

fn fits(s: &str, limit: usize) -> bool {
    s.chars().count() <= limit
}

fn depth(name: &str) -> usize {
    name.matches('/').count()
}

// the module itself or anything below it
fn inside(dep: &str, root: &str) -> bool {
    dep == root || dep.strip_prefix(root).is_some_and(|r| r.starts_with('/'))
}

// importance: own files plus how many other modules depend on it
fn importance(mods: &BTreeMap<String, Module>, name: &str) -> usize {
    let dependents = mods
        .iter()
        .filter(|(n, m)| n.as_str() != name && m.deps.contains(name))
        .count();
    mods[name].files + dependents
}

// deepest module first, least important first, name breaks ties
fn rollup_candidate(mods: &BTreeMap<String, Module>) -> Option<String> {
    mods.keys()
        .filter(|n| n.contains('/'))
        .min_by(|a, b| {
            depth(b)
                .cmp(&depth(a))
                .then_with(|| importance(mods, a).cmp(&importance(mods, b)))
                .then_with(|| a.cmp(b))
        })
        .cloned()
}

// merge `name` into its parent: sum files, merge defs and deps, drop deps that
// point inside the rolled subtree, and repoint other modules' deps at the parent
fn roll_up(
    mods: &mut BTreeMap<String, Module>,
    kids: &Children,
    bare: &BTreeSet<String>,
    name: &str,
) {
    let Some(child) = mods.remove(name) else {
        return;
    };
    let parent_name = name[..name.rfind('/').unwrap_or(0)].to_string();
    let parent = mods.entry(parent_name.clone()).or_default();
    parent.files += child.files;
    if parent.contains.is_empty() {
        parent.contains = kids
            .get(&parent_name)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
    }
    // a dir with no files of its own is just a path segment: name its
    // children in its place as `dir/child` so they are not lost when it rolls
    if bare.contains(name) && !child.contains.is_empty() {
        let last = &name[name.rfind('/').map_or(0, |i| i + 1)..];
        parent.contains.retain(|c| c != last);
        parent
            .contains
            .extend(child.contains.iter().map(|c| format!("{last}/{c}")));
    }
    parent.defs.extend(child.defs);
    parent.deps.extend(child.deps);
    for (n, m) in mods.iter_mut() {
        let moved: Vec<String> = m.deps.iter().filter(|d| inside(d, name)).cloned().collect();
        for d in moved {
            m.deps.remove(&d);
            m.deps.insert(parent_name.clone());
        }
        // a module never depends on itself or on its own subtree
        m.deps.retain(|d| !inside(d, n));
    }
}

/// Render `mods` within `limit` chars. Output is unchanged when everything fits.
pub(crate) fn fit(mut mods: BTreeMap<String, Module>, limit: usize) -> String {
    let kids = child_names(&mods);
    // dirs that only exist as ancestors of modules (no files of their own)
    let bare: BTreeSet<String> = kids
        .iter()
        .flat_map(|(p, ks)| ks.iter().map(move |k| format!("{p}/{k}")))
        .filter(|d| !mods.contains_key(d))
        .collect();
    let full = render_all(&mods, TOP_DEFS);
    if fits(&full, limit) {
        return full;
    }
    while let Some(name) = rollup_candidate(&mods) {
        // siblings equally unimportant roll up together so a directory of
        // look-alike children becomes one entry, not a ragged half-list
        let parent = &name[..name.rfind('/').unwrap_or(0)];
        let level = importance(&mods, &name);
        let group: Vec<String> = mods
            .keys()
            .filter(|n| {
                depth(n) == depth(&name)
                    && n.rfind('/').map(|i| &n[..i]) == Some(parent)
                    && importance(&mods, n) <= level
            })
            .cloned()
            .collect();
        for n in &group {
            roll_up(&mut mods, &kids, &bare, n);
        }
        let out = render_all(&mods, TOP_DEFS);
        if fits(&out, limit) {
            return out;
        }
    }
    // only top-level areas remain: shrink per-entry detail
    for top in (0..TOP_DEFS).rev() {
        let out = render_all(&mods, top);
        if fits(&out, limit) {
            return out;
        }
    }
    for form in [render_compact, render_dense, render_names, render_areas] {
        let out = form(&mods);
        if fits(&out, limit) {
            return out;
        }
    }
    degenerate(&mods, limit)
}

// more areas than chars: keep every contains line (child names are the point)
// and cut the area list at a line boundary to make room
fn degenerate(mods: &BTreeMap<String, Module>, limit: usize) -> String {
    let tail: String = mods
        .iter()
        .filter(|(_, m)| !m.contains.is_empty())
        .map(|(n, m)| format!("module {n}\n{}", contains_line(m)))
        .collect();
    let mut cut = String::new();
    let room = limit.saturating_sub(tail.chars().count());
    for l in render_areas(mods).lines() {
        if cut.chars().count() + l.chars().count() + 1 > room {
            break;
        }
        cut.push_str(l);
        cut.push('\n');
    }
    cut.push_str(&tail);
    // contains lines alone can overflow: cut at a line boundary, last resort
    let mut out = String::new();
    for l in cut.lines() {
        if out.chars().count() + l.chars().count() + 1 > limit {
            break;
        }
        out.push_str(l);
        out.push('\n');
    }
    out
}
