//! Manifests read from disk for entry point detection: Cargo.toml bin
//! targets, pyproject.toml scripts, and package.json targets. Parsing is
//! just enough of each format; nothing is resolved or executed.

use std::path::Path;

use serde_json::Value;

use crate::entry_points_dist::sources_for;

/// A manifest's directory (no trailing `/`) and text.
pub(crate) type Manifest = (String, String);

#[derive(Default)]
pub(crate) struct Manifests {
    pub(crate) cargo: Vec<Manifest>,
    pub(crate) pyproject: Vec<Manifest>,
    pub(crate) package: Vec<Manifest>,
}

/// A package.json target: path, kind, name, reason.
pub(crate) type PkgTarget = (String, &'static str, String, String);

impl Manifests {
    /// Find and read every manifest under the roots, sorted by directory.
    pub(crate) fn read(roots: &[String]) -> Manifests {
        let mut m = Manifests::default();
        for r in roots {
            walk(Path::new(r), &mut m);
        }
        m.cargo.sort();
        m.pyproject.sort();
        m.package.sort();
        m
    }

    /// True when the file is a cargo bin target: src/main.rs, src/bin/x.rs,
    /// src/bin/x/main.rs, or a `[[bin]] path` of a Cargo.toml.
    pub(crate) fn is_cargo_bin(&self, path: &str) -> bool {
        self.cargo.iter().any(|(dir, text)| {
            let Some(rel) = path
                .strip_prefix(dir.as_str())
                .and_then(|r| r.strip_prefix('/'))
            else {
                return false;
            };
            let parts: Vec<&str> = rel.split('/').collect();
            let implicit = match parts.as_slice() {
                ["src", "main.rs"] => true,
                ["src", "bin", f] => f.ends_with(".rs"),
                ["src", "bin", _, "main.rs"] => true,
                _ => false,
            };
            implicit || explicit_bin_paths(text).iter().any(|p| p == rel)
        })
    }

    /// `name = "module:func"` scripts of every pyproject as
    /// (pyproject dir, script name, target).
    pub(crate) fn py_scripts(&self) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for (dir, text) in &self.pyproject {
            let mut in_scripts = false;
            for line in text.lines() {
                let line = line.split('#').next().unwrap_or("").trim();
                if line.starts_with('[') {
                    let s = line.trim_matches(|c| c == '[' || c == ']').trim();
                    in_scripts = matches!(
                        s,
                        "project.scripts" | "project.gui-scripts" | "tool.poetry.scripts"
                    );
                } else if let Some((k, v)) = line.split_once('=').filter(|_| in_scripts) {
                    let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
                    out.push((dir.clone(), k.trim().to_string(), v.to_string()));
                }
            }
        }
        out
    }

    /// The files package.json fields point at (main, module, bin, exports)
    /// that exist on disk. File entries are kind export, bins are scripts.
    pub(crate) fn package_targets(&self) -> Vec<PkgTarget> {
        let mut out = Vec::new();
        for (dir, text) in &self.package {
            let Ok(v) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            let pkg_name = v.get("name").and_then(Value::as_str).unwrap_or("bin");
            let mut found: Vec<(&'static str, String, String, &str)> = Vec::new();
            for field in ["main", "module"] {
                if let Some(t) = v.get(field).and_then(Value::as_str) {
                    found.push(("export", field.to_string(), t.to_string(), field));
                }
            }
            match v.get("bin") {
                Some(Value::String(t)) => {
                    found.push(("script", pkg_name.to_string(), t.clone(), "bin"))
                }
                Some(Value::Object(m)) => {
                    for (k, t) in m {
                        if let Some(t) = t.as_str() {
                            found.push(("script", k.clone(), t.to_string(), "bin"));
                        }
                    }
                }
                _ => {}
            }
            if let Some(e) = v.get("exports") {
                for (name, t) in export_targets(e) {
                    found.push(("export", name, t, "exports"));
                }
            }
            for (kind, name, target, field) in found {
                let rel = target.trim_start_matches("./");
                if rel.ends_with(".json") {
                    continue;
                }
                let path = format!("{dir}/{rel}");
                let reason = format!("{field} field of package.json");
                if !rel.contains('*') && Path::new(&path).is_file() {
                    out.push((path, kind, name, reason));
                    continue;
                }
                for src in sources_for(dir, rel) {
                    out.push((src, kind, name.clone(), reason.clone()));
                }
            }
        }
        out
    }
}

// `[[bin]]` tables' `path = "..."` values
fn explicit_bin_paths(text: &str) -> Vec<String> {
    let mut in_bin = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            in_bin = line == "[[bin]]";
        } else if let Some(("path", v)) = line.split_once('=').map(|(k, v)| (k.trim(), v)) {
            if in_bin {
                out.push(v.trim().trim_matches(|c| c == '"' || c == '\'').to_string());
            }
        }
    }
    out
}

// (export name, target) pairs of an `exports` value: "." for a bare string
// or a conditions object, the subpath key otherwise
fn export_targets(e: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match e {
        Value::Object(m) if m.keys().any(|k| k.starts_with('.')) => {
            for (k, v) in m {
                strings(v, &mut |t| out.push((k.clone(), t)));
            }
        }
        _ => strings(e, &mut |t| out.push((".".to_string(), t))),
    }
    out
}

fn strings(v: &Value, f: &mut impl FnMut(String)) {
    match v {
        Value::String(s) => f(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| strings(x, f)),
        Value::Object(m) => m.values().for_each(|x| strings(x, f)),
        _ => {}
    }
}

fn walk(dir: &Path, m: &mut Manifests) {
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
                walk(&path, m);
            }
            continue;
        }
        let slot = match name.as_ref() {
            "Cargo.toml" => &mut m.cargo,
            "pyproject.toml" => &mut m.pyproject,
            "package.json" => &mut m.package,
            _ => continue,
        };
        if let (Some(d), Ok(text)) = (dir.to_str(), std::fs::read_to_string(&path)) {
            slot.push((d.to_string(), text));
        }
    }
}
