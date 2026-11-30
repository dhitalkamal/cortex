//! INTERIM source of the map page data: file nodes and import edges built from
//! `overview`. It will be replaced by `Agent::code_graph` from the
//! feat/map-graph branch after that merges. Edges carry line 1 column 1 because
//! the overview has no import positions.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::agent::Agent;

// path relative to root with `/` separators, None when outside the root
fn rel_path<'a>(root: &str, path: &'a str) -> Option<&'a str> {
    path.strip_prefix(root.trim_end_matches('/'))?
        .strip_prefix('/')
}

impl Agent {
    /// `{nodes, edges}` for the map page: one file node per project file under
    /// `root`, one `imports` edge per file dependency, both sorted by path.
    pub fn map_interim_json(&self, root: &str) -> Value {
        let mut paths = BTreeSet::new();
        let mut pairs = BTreeSet::new();
        for f in self.overview().files {
            let Some(from) = rel_path(root, &f.path) else {
                continue;
            };
            paths.insert(from.to_string());
            for dep in &f.depends_on {
                if let Some(to) = rel_path(root, dep) {
                    pairs.insert((from.to_string(), to.to_string()));
                }
            }
        }
        let nodes: Vec<Value> = paths
            .iter()
            .map(|p| json!({"id": p, "kind": "file", "name": p, "path": p, "line": 1, "public": true}))
            .collect();
        let edges: Vec<Value> = pairs
            .into_iter()
            .map(|(from, to)| {
                json!({"from": from, "to": to, "kind": "imports", "confidence": "exact",
                       "path": from, "line": 1, "column": 1})
            })
            .collect();
        json!({"nodes": nodes, "edges": edges})
    }
}
