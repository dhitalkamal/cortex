//! Builds the map page JSON (see `map_page`) from the real analyses: the code
//! graph, entry points, dead code, problems and clusters. Everything is
//! keyed by graph node ids, which are root-relative, so no machine path
//! reaches the page.

use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Value};

use crate::agent::Agent;
use crate::code_graph_types::CodeGraph;

// resolves analysis findings (absolute paths) to graph node ids
struct Ids<'a> {
    root: &'a str,
    files: BTreeSet<&'a str>,
    defs: HashMap<(&'a str, &'a str, usize), &'a str>,
}

impl<'a> Ids<'a> {
    fn new(root: &'a str, graph: &'a CodeGraph) -> Self {
        let mut files = BTreeSet::new();
        let mut defs = HashMap::new();
        for n in &graph.nodes {
            if n.kind == "file" {
                files.insert(n.id.as_str());
            } else {
                defs.insert((n.path.as_str(), n.name.as_str(), n.line), n.id.as_str());
            }
        }
        Ids { root, files, defs }
    }

    // root-relative form of an absolute path; None when outside the root
    fn rel<'p>(&self, abs: &'p str) -> Option<&'p str> {
        abs.strip_prefix(self.root)?.strip_prefix('/')
    }

    fn file(&self, abs: &str) -> Option<String> {
        let p = self.rel(abs)?;
        self.files.get(p).map(|s| s.to_string())
    }

    fn def(&self, abs: &str, name: &str, line: usize) -> Option<String> {
        let p = self.rel(abs)?;
        self.defs.get(&(p, name, line)).map(|s| s.to_string())
    }
}

fn sorted_unique(ids: Vec<String>) -> Value {
    let set: BTreeSet<String> = ids.into_iter().collect();
    json!(set.into_iter().collect::<Vec<_>>())
}

impl Agent {
    /// Page JSON for the map: real analysis mapped to the map_page contract.
    pub fn map_page_json(&self, root: &str) -> Value {
        let root = root.trim_end_matches('/');
        let graph = self.code_graph(Some(root));
        let ids = Ids::new(root, &graph);

        // an entry point inside a def maps to that def, else to its file
        let entries = self
            .entry_points(Some(root))
            .iter()
            .filter_map(|e| {
                ids.def(&e.path, &e.name, e.line)
                    .or_else(|| ids.file(&e.path))
            })
            .collect();
        let dead = self
            .dead_code(Some(root))
            .iter()
            .filter_map(|d| {
                if d.kind == "file" {
                    ids.file(&d.path)
                } else {
                    ids.def(&d.path, &d.name, d.line)
                }
            })
            .collect();
        let clusters: Vec<Value> = self
            .clusters(root)
            .into_iter()
            .map(|c| json!({"name": c.name, "files": c.files}))
            .collect();

        json!({
            "nodes": graph.nodes,
            "edges": graph.edges,
            "entry_points": sorted_unique(entries),
            "dead_code": sorted_unique(dead),
            "problems": self.map_problems(root, &ids),
            "clusters": clusters,
        })
    }

    // dead code has its own section, so only cycle, hot spot and oversized
    // problems are kept
    fn map_problems(&self, root: &str, ids: &Ids) -> Vec<Value> {
        let prefix = format!("{root}/");
        let mut out = Vec::new();
        for p in self.problems(Some(root)) {
            let note = p.message.replace(&prefix, "");
            match p.kind {
                "cycle" => {
                    let list = p.message.strip_prefix("import cycle: ").unwrap_or("");
                    let mut nodes: Vec<String> =
                        list.split(" -> ").filter_map(|a| ids.file(a)).collect();
                    // the message repeats the first file to close the loop
                    nodes.pop();
                    out.push(json!({"kind": "cycle", "nodes": nodes, "note": note}));
                }
                "hot_spot" | "oversized" => {
                    if let Some(id) = ids.file(&p.path) {
                        out.push(json!({"kind": p.kind, "nodes": [id], "note": note}));
                    }
                }
                _ => {}
            }
        }
        out
    }
}
