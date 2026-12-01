//! Source files that package.json scripts and github workflows run by path
//! (`nub scripts/check.ts`, `python tools/gen.py`): entry files, found by
//! reading the path-like tokens of those commands. Nothing is executed.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use crate::entry_points::Ctx;

const WHY_PACKAGE: &str = "named in package.json scripts";
const WHY_CI: &str = "named in a ci workflow";

/// Whether an entry came from this detector. bin and pyproject script
/// entries share the `script` kind but are not told apart by it.
pub(crate) fn is_script_ref(e: &crate::entry_points::EntryPoint) -> bool {
    e.kind == "script" && (e.reason == WHY_PACKAGE || e.reason == WHY_CI)
}

const EXTS: [&str; 7] = [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py"];

pub(crate) fn detect(ctx: &mut Ctx) {
    let mut found: BTreeSet<(String, &'static str)> = BTreeSet::new();
    for (dir, text) in &ctx.manifests.package {
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        let Some(scripts) = v.get("scripts").and_then(Value::as_object) else {
            continue;
        };
        for cmd in scripts.values().filter_map(Value::as_str) {
            for rel in path_tokens(cmd) {
                if let Some(p) = existing(&ctx.roots, &[dir.as_str()], &rel) {
                    found.insert((p, WHY_PACKAGE));
                }
            }
        }
    }
    for root in &ctx.roots {
        for yml in workflow_files(Path::new(root)) {
            let Ok(text) = std::fs::read_to_string(&yml) else {
                continue;
            };
            let mut bases = vec![root.clone()];
            bases.extend(working_dirs(&text).iter().map(|d| format!("{root}/{d}")));
            for rel in path_tokens(&text) {
                if let Some(p) = existing(&ctx.roots, &bases, &rel) {
                    found.insert((p, WHY_CI));
                }
            }
        }
    }
    for (p, why) in found {
        let name = p.rsplit('/').next().unwrap_or(&p).to_string();
        ctx.add(&p, 1, "script", &name, why.to_string());
    }
}

// relative path-like tokens of a command text that end in a source extension
fn path_tokens(text: &str) -> BTreeSet<String> {
    let is_sep =
        |c: char| c.is_whitespace() || matches!(c, '|' | '>' | '<' | '&' | ';' | '"' | '\'' | '=');
    text.split(is_sep)
        .map(|t| t.strip_prefix("./").unwrap_or(t))
        .filter(|t| {
            !t.is_empty()
                && !t.contains(['$', '*', '{'])
                && !t.contains("://")
                && !t.starts_with(['-', '/'])
                && !t.split('/').any(|c| c == "..")
                && EXTS.iter().any(|e| t.ends_with(e))
        })
        .map(str::to_string)
        .collect()
}

// the first base the token resolves against to a file inside a project root
fn existing(roots: &[String], bases: &[impl AsRef<str>], rel: &str) -> Option<String> {
    bases.iter().find_map(|b| {
        let path = format!("{}/{rel}", b.as_ref());
        let inside = roots.iter().any(|r| {
            path.strip_prefix(r.as_str())
                .is_some_and(|x| x.starts_with('/'))
        });
        (inside && Path::new(&path).is_file()).then_some(path)
    })
}

// `working-directory: x` values of a workflow, without quotes or `./`
fn working_dirs(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim().trim_start_matches("- ");
            let v = l.strip_prefix("working-directory:")?;
            let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
            let v = v.strip_prefix("./").unwrap_or(v).trim_end_matches('/');
            (!v.is_empty()
                && !v.contains(['$', '{'])
                && !v.starts_with(['/', '.'])
                && !v.split('/').any(|c| c == ".."))
            .then(|| v.to_string())
        })
        .collect()
}

// .github/workflows/*.yml and .github/actions/**/action.yml under a root
fn workflow_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let is_yml = |p: &Path| matches!(p.extension().and_then(|e| e.to_str()), Some("yml" | "yaml"));
    if let Ok(entries) = std::fs::read_dir(root.join(".github/workflows")) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && is_yml(&p) {
                out.extend(p.to_str().map(str::to_string));
            }
        }
    }
    action_files(&root.join(".github/actions"), &mut out);
    out.sort();
    out
}

fn action_files(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            action_files(&p, out);
        } else if matches!(
            p.file_name().and_then(|n| n.to_str()),
            Some("action.yml" | "action.yaml")
        ) {
            out.extend(p.to_str().map(str::to_string));
        }
    }
}
