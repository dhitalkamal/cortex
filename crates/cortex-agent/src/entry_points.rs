//! Entry points of a loaded program: where execution or a framework starts
//! (mains, tests, routes, scripts, package exports). Facts come from cheap
//! text scans of the loaded sources plus manifests read from disk under the
//! loaded roots; the engine has no model for most of them.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::agent::Agent;
use crate::entry_points_manifest::Manifests;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct EntryPoint {
    pub path: String,
    pub line: usize,
    pub kind: &'static str,
    pub name: String,
    pub reason: String,
}

/// One loaded source file, as the detectors see it.
pub(crate) struct Src {
    pub(crate) path: String,
    pub(crate) text: String,
}

/// What every detector reads: loaded sources, roots, manifests, and the
/// entries found so far.
pub(crate) struct Ctx {
    pub(crate) files: Vec<Src>,
    pub(crate) roots: Vec<String>,
    pub(crate) manifests: Manifests,
    pub(crate) out: Vec<EntryPoint>,
}

impl Ctx {
    pub(crate) fn add(
        &mut self,
        path: &str,
        line: usize,
        kind: &'static str,
        name: &str,
        why: String,
    ) {
        self.out.push(EntryPoint {
            path: path.to_string(),
            line,
            kind,
            name: name.to_string(),
            reason: why,
        });
    }

    /// Text of a loaded file by absolute path.
    pub(crate) fn text_of(&self, path: &str) -> Option<&str> {
        self.files
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.text.as_str())
    }

    /// Path relative to the loaded root that holds it.
    pub(crate) fn rel<'a>(&self, path: &'a str) -> &'a str {
        self.roots
            .iter()
            .find_map(|r| path.strip_prefix(r.as_str())?.strip_prefix('/'))
            .unwrap_or(path)
    }
}

impl Agent {
    /// Entry points of the loaded program, optionally only files under
    /// `root`, sorted by (path, line, kind, name) with identical entries
    /// merged. Every reason names the fact that made the entry.
    pub fn entry_points(&self, root: Option<&str>) -> Vec<EntryPoint> {
        let files = self
            .engine
            .open_files()
            .into_iter()
            .filter_map(|f| {
                Some(Src {
                    path: self.engine.path_of(f)?,
                    text: self.engine.text(f),
                })
            })
            .collect();
        let mut ctx = Ctx {
            files,
            roots: self.roots.clone(),
            manifests: Manifests::read(&self.roots),
            out: Vec::new(),
        };
        crate::entry_points_rust::detect(&mut ctx);
        crate::entry_points_python::detect(&mut ctx);
        crate::entry_points_django::detect(&mut ctx);
        crate::entry_points_ts::detect(&mut ctx);
        crate::entry_points_go::detect(&mut ctx);
        crate::entry_points_scripts::detect(&mut ctx);
        finish(ctx.out, root)
    }
}

fn finish(mut out: Vec<EntryPoint>, root: Option<&str>) -> Vec<EntryPoint> {
    if let Some(root) = root {
        let root = root.trim_end_matches('/');
        out.retain(|e| {
            e.path
                .strip_prefix(root)
                .is_some_and(|r| r.starts_with('/'))
        });
    }
    out.sort_by(|a, b| (&a.path, a.line, a.kind, &a.name).cmp(&(&b.path, b.line, b.kind, &b.name)));
    let mut seen = BTreeSet::new();
    out.retain(|e| seen.insert((e.path.clone(), e.line, e.kind, e.name.clone())));
    out
}
