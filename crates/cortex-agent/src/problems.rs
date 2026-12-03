//! Problems report: import cycles, dead code, hot spots and oversized
//! files, merged into one sorted list. Each kind lives in its own module.

use cortex_core::index::{Index, Resolution};
use serde::Serialize;

use crate::agent::Agent;
use crate::dead_code::DeadFinding;
use crate::problems_cycles::cycles;
use crate::problems_edges::import_edges;
use crate::problems_hot::{hot_spots, oversized};

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: String,
    pub line: usize,
    pub kind: &'static str,
    pub message: String,
    pub fix: String,
    pub evidence: String,
}

impl Agent {
    /// Cycles, dead code, hot spots and oversized files under `root` (the
    /// whole project when None), sorted by (path, line, kind, message).
    pub fn problems(&self, root: Option<&str>) -> Vec<Problem> {
        let index = Index::new(self.engine.graph());
        let res = index.resolve_all();
        let entries = self.entry_points(None);
        let dead = self.dead_code_with(&index, &res, &entries, None);
        self.problems_from(&index, &res, &dead, root)
    }

    /// `problems` over an index, resolution and whole-project dead findings
    /// the caller already computed from this agent's current graph.
    pub(crate) fn problems_from<'g>(
        &self,
        index: &Index<'g>,
        res: &Resolution<'g>,
        dead: &[DeadFinding],
        root: Option<&str>,
    ) -> Vec<Problem> {
        let mut out = cycles(self, index, res);
        let edges = import_edges(self, index);
        out.extend(hot_spots(self, res, &edges));
        out.extend(oversized(self));
        out.extend(dead.iter().cloned().map(dead_problem));
        finish(out, root)
    }
}

fn dead_problem(f: DeadFinding) -> Problem {
    let (kind, message) = if f.kind == "file" {
        ("dead_file", format!("unreferenced file {}", f.path))
    } else {
        (
            "dead_def",
            format!("unused {} {} ({})", f.kind, f.name, f.confidence),
        )
    };
    let fix = if f.confidence == "exact" {
        "remove".to_string()
    } else {
        format!("remove after checking the maybe-use at {}", f.evidence)
    };
    Problem {
        path: f.path,
        line: f.line,
        kind,
        message,
        fix,
        evidence: f.evidence,
    }
}

fn finish(mut out: Vec<Problem>, root: Option<&str>) -> Vec<Problem> {
    if let Some(root) = root {
        let root = root.trim_end_matches('/');
        out.retain(|p| {
            p.path
                .strip_prefix(root)
                .is_some_and(|r| r.starts_with('/'))
        });
    }
    out.sort_by(|a, b| {
        (&a.path, a.line, a.kind, &a.message).cmp(&(&b.path, b.line, b.kind, &b.message))
    });
    out
}
