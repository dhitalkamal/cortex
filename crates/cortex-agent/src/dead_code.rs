//! Dead code report: files nobody imports and defs no entry point reaches.
//! This file owns the report shape and ordering; the facts, the file check
//! and the reachability walk live in the dead_code_* modules.

use std::collections::BTreeSet;

use cortex_core::index::{Index, Resolution};
use serde::Serialize;

use crate::agent::Agent;
use crate::dead_code_facts::Facts;
use crate::dead_code_files::dead_files;
use crate::dead_code_reach::Scan;
use crate::entry_points::EntryPoint;
use crate::entry_points_scan::file_name;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct DeadFinding {
    pub path: String,
    pub line: usize,
    pub kind: &'static str,
    pub name: String,
    pub confidence: &'static str,
    pub evidence: String,
}

impl Agent {
    /// Dead files and defs under `root` (the whole project when None),
    /// sorted by (path, line, kind, name). "exact" means nothing refers to
    /// the item; "possible" means only maybe-uses or other dead code does.
    pub fn dead_code(&self, root: Option<&str>) -> Vec<DeadFinding> {
        let entries = self.entry_points(None);
        let index = Index::new(self.engine.graph());
        let res = index.resolve_all();
        self.dead_code_with(&index, &res, &entries, root)
    }

    /// `dead_code` over an index, resolution and entry points the caller
    /// already computed from this agent's current graph.
    pub(crate) fn dead_code_with<'g>(
        &self,
        index: &Index<'g>,
        res: &Resolution<'g>,
        entries: &[EntryPoint],
        root: Option<&str>,
    ) -> Vec<DeadFinding> {
        let facts = Facts::new(self, entries.to_vec());
        let graph = self.engine.graph();
        let importers = graph.importers_map(index);
        let possible = graph.possible_usages_map(index);
        let dead = dead_files(self, &facts, index, res, &importers);
        let scan = Scan {
            agent: self,
            facts: &facts,
            index,
            res,
            dead_files: &dead,
            importers: &importers,
            possible: &possible,
        };
        let mut out = scan.dead_defs();
        let dead_paths: BTreeSet<String> = dead
            .iter()
            .map(|f| self.engine.path_of(*f).unwrap_or_default())
            .collect();
        // the file finding already covers guesses inside a dead file; exact
        // defs there stay because they are facts, not guesses
        out.retain(|f| f.confidence != "possible" || !dead_paths.contains(&f.path));
        for path in dead_paths {
            out.push(DeadFinding {
                line: 1,
                kind: "file",
                name: file_name(&path).to_string(),
                confidence: "exact",
                evidence: format!("{path}:1"),
                path,
            });
        }
        finish(out, root)
    }
}

fn finish(mut out: Vec<DeadFinding>, root: Option<&str>) -> Vec<DeadFinding> {
    if let Some(root) = root {
        let root = root.trim_end_matches('/');
        out.retain(|f| {
            f.path
                .strip_prefix(root)
                .is_some_and(|r| r.starts_with('/'))
        });
    }
    out.sort_by(|a, b| (&a.path, a.line, a.kind, &a.name).cmp(&(&b.path, b.line, b.kind, &b.name)));
    let mut seen = BTreeSet::new();
    out.retain(|f| seen.insert((f.path.clone(), f.line, f.kind, f.name.clone())));
    out
}
