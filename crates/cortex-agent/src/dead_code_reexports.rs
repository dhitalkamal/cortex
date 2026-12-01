//! Files an api file forwards wholesale (`export * from`, `export * as ns
//! from`, `export type * from`), transitively. Everything they export is part
//! of the package's public API even though no def is named by an import.
//!
//! The engine does not record `export * as`, so the statements are read from
//! the text and relative specifiers resolved the way TS ESM does: a `.js`
//! specifier names the `.ts` / `.tsx` source beside it.

use std::collections::{BTreeSet, HashSet};

/// Paths reached from `api_files` through star re-exports. `files` holds every
/// loaded (path, text) pair. Cycle-safe: a path is expanded once.
pub(crate) fn star_reexported(
    api_files: &HashSet<String>,
    files: &[(String, String)],
) -> BTreeSet<String> {
    let texts: std::collections::HashMap<&str, &str> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let mut seen: BTreeSet<String> = api_files.iter().cloned().collect();
    let mut todo: Vec<String> = seen.iter().cloned().collect();
    let mut out = BTreeSet::new();
    while let Some(path) = todo.pop() {
        let Some(text) = texts.get(path.as_str()) else {
            continue;
        };
        for spec in star_specifiers(text) {
            let Some(target) = resolve(&path, &spec, |t| texts.contains_key(t)) else {
                continue;
            };
            if seen.insert(target.clone()) {
                out.insert(target.clone());
                todo.push(target);
            }
        }
    }
    out
}

// the module specifier of every `export *`-style statement
fn star_specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices("export") {
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if !text[line_start..at].trim().is_empty() {
            continue;
        }
        let rest = text[at + "export".len()..].trim_start();
        let rest = rest.strip_prefix("type").map_or(rest, str::trim_start);
        if !rest.starts_with('*') {
            continue;
        }
        let Some((_, after)) = rest.split_once(" from") else {
            continue;
        };
        let after = after.trim_start();
        let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        if let Some(spec) = after[1..].split(quote).next() {
            out.push(spec.to_string());
        }
    }
    out
}

/// The loaded path a relative module specifier written in `from` names;
/// `exists` says whether a candidate path is a loaded file.
pub(crate) fn resolve(from: &str, spec: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    if !spec.starts_with('.') {
        return None;
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for seg in spec.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let base = parts.join("/");
    let stem = base
        .strip_suffix(".js")
        .or_else(|| base.strip_suffix(".jsx"))
        .or_else(|| base.strip_suffix(".mjs"))
        .or_else(|| base.strip_suffix(".cjs"))
        .unwrap_or(&base);
    let mut tries = vec![base.clone()];
    for ext in ["ts", "tsx", "js", "jsx", "mjs", "cjs"] {
        tries.push(format!("{stem}.{ext}"));
        tries.push(format!("{base}/index.{ext}"));
    }
    tries.into_iter().find(|t| exists(t))
}
