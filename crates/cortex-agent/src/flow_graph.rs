//! Shared plumbing for the graph-walking tools (flow, explain, path, affected):
//! how a caller names a node, the traversal limits, and an adjacency index
//! built once from one `code_graph` call so a walk never re-queries the engine.

use std::collections::BTreeMap;

use crate::code_graph_types::{CodeGraph, Edge, EdgeKind, Node};

/// Where a walk starts: an exact node id, or a file and optionally a symbol
/// in it (and a definition line to pick among same-named ones).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeRef {
    Id(String),
    At {
        path: String,
        symbol: Option<String>,
        line: Option<usize>,
    },
}

/// Limits shared by the walks. `None` means the tool's own default.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TraversalOpts {
    /// follow name-only (possible) edges too
    pub include_possible: bool,
    pub max_depth: Option<usize>,
    pub max_nodes: Option<usize>,
}

/// Nodes by id plus outgoing and incoming edges per node. Edge lists are
/// sorted by (other node id, kind, evidence path, line, column), so a walk
/// that takes the first edge per neighbor is deterministic.
pub(crate) struct GraphIndex {
    nodes: BTreeMap<String, Node>,
    out: BTreeMap<String, Vec<Edge>>,
    inc: BTreeMap<String, Vec<Edge>>,
}

fn sort_key<'a>(e: &'a Edge, other: &'a str) -> (&'a str, EdgeKind, &'a str, usize, usize) {
    (other, e.kind, &e.path, e.line, e.column)
}

impl GraphIndex {
    pub(crate) fn new(graph: CodeGraph) -> Self {
        let mut out: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
        let mut inc: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
        for e in graph.edges {
            out.entry(e.from.clone()).or_default().push(e.clone());
            inc.entry(e.to.clone()).or_default().push(e);
        }
        for list in out.values_mut() {
            list.sort_by(|a, b| sort_key(a, &a.to).cmp(&sort_key(b, &b.to)));
        }
        for list in inc.values_mut() {
            list.sort_by(|a, b| sort_key(a, &a.from).cmp(&sort_key(b, &b.from)));
        }
        let nodes = graph.nodes.into_iter().map(|n| (n.id.clone(), n)).collect();
        Self { nodes, out, inc }
    }

    pub(crate) fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub(crate) fn outgoing(&self, id: &str) -> &[Edge] {
        self.out.get(id).map_or(&[], Vec::as_slice)
    }

    // for the reverse walks (explain, affected), not used by flow
    #[allow(dead_code)]
    pub(crate) fn incoming(&self, id: &str) -> &[Edge] {
        self.inc.get(id).map_or(&[], Vec::as_slice)
    }

    /// The node a reference names, or a lowercase error saying why none does.
    /// `root` is stripped from absolute paths, matching `code_graph(root)`.
    pub(crate) fn resolve(&self, root: Option<&str>, from: &NodeRef) -> Result<&Node, String> {
        match from {
            NodeRef::Id(id) => self.node(id).ok_or_else(|| format!("no node with id {id}")),
            NodeRef::At { path, symbol, line } => {
                let rel = relative_path(root, path);
                let Some(symbol) = symbol else {
                    return self
                        .node(&rel)
                        .filter(|n| n.kind == "file")
                        .ok_or_else(|| format!("no file {rel} in the project"));
                };
                // nodes iterate in id order, so the candidates come out sorted
                let found: Vec<&Node> = self
                    .nodes
                    .values()
                    .filter(|n| n.kind != "file" && n.path == rel && &n.name == symbol)
                    .filter(|n| line.is_none_or(|l| n.line == l))
                    .collect();
                match found.as_slice() {
                    [one] => Ok(one),
                    [] => Err(format!("no definition {symbol} in {rel}")),
                    many => {
                        let ids: Vec<&str> = many.iter().map(|n| n.id.as_str()).collect();
                        Err(format!(
                            "{symbol} in {rel} is ambiguous, pass line or id: {}",
                            ids.join(", ")
                        ))
                    }
                }
            }
        }
    }
}

fn relative_path(root: Option<&str>, path: &str) -> String {
    if let Some(root) = root {
        let root = root.trim_end_matches('/');
        if let Some(rest) = path.strip_prefix(root).and_then(|r| r.strip_prefix('/')) {
            return rest.to_string();
        }
    }
    path.to_string()
}
