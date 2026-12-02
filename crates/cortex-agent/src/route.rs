//! `path`: the shortest chain of edges from one node to another. Breadth-first
//! over the sorted adjacency lists of `GraphIndex`, so the first route found
//! is the shortest and ties resolve by sorted neighbour order.

use std::collections::{BTreeMap, VecDeque};

use serde::Serialize;

use crate::code_graph_types::{Confidence, Edge, EdgeKind};
use crate::flow::{confidence_label, kind_label};
use crate::flow_graph::{GraphIndex, NodeRef, TraversalOpts};
use crate::Agent;

const DEFAULT_PATH_HOPS: usize = 12;

/// One hop of a path: the node reached, the edge kind and confidence that
/// led to it, and the site that proves the edge.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct PathStep {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub path: String,
    pub line: usize,
    pub edge: String,
    pub confidence: String,
    pub evidence_path: String,
    pub evidence_line: usize,
    pub evidence_column: usize,
}

/// The route between two nodes (`from` and `to` are resolved ids). `steps`
/// excludes the start; `possible_path_exists` is set only when nothing was
/// found over exact edges but name-only edges would connect the ends.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct PathResult {
    pub from: String,
    pub to: String,
    pub found: bool,
    pub steps: Vec<PathStep>,
    pub possible_path_exists: bool,
}

// the shortest edge chain from `from` to `to`, or None
fn search<'a>(
    index: &'a GraphIndex,
    from: &'a str,
    to: &str,
    max_hops: usize,
    possible: bool,
) -> Option<Vec<&'a Edge>> {
    // node id -> (depth, edge that first reached it)
    let mut reached: BTreeMap<&str, (usize, Option<&Edge>)> = BTreeMap::new();
    reached.insert(from, (0, None));
    let mut queue = VecDeque::from([from]);
    while let Some(at) = queue.pop_front() {
        if at == to {
            break;
        }
        let depth = reached[at].0;
        if depth >= max_hops {
            continue;
        }
        for e in index.outgoing(at) {
            let wanted =
                e.kind != EdgeKind::Contains && (possible || e.confidence == Confidence::Exact);
            if wanted && !reached.contains_key(e.to.as_str()) {
                reached.insert(&e.to, (depth + 1, Some(e)));
                queue.push_back(&e.to);
            }
        }
    }
    reached.get(to)?;
    let mut chain = Vec::new();
    let mut cur = to;
    while let Some(e) = reached[cur].1 {
        chain.push(e);
        cur = &e.from;
    }
    chain.reverse();
    Some(chain)
}

fn step_of(index: &GraphIndex, e: &Edge) -> Result<PathStep, String> {
    let n = index
        .node(&e.to)
        .ok_or_else(|| format!("graph edge points at unknown node {}", e.to))?;
    Ok(PathStep {
        id: n.id.clone(),
        kind: n.kind.clone(),
        name: n.name.clone(),
        path: n.path.clone(),
        line: n.line,
        edge: kind_label(e.kind).to_string(),
        confidence: confidence_label(e.confidence).to_string(),
        evidence_path: e.path.clone(),
        evidence_line: e.line,
        evidence_column: e.column,
    })
}

impl Agent {
    /// The shortest route from `from` to `to` over calls, references,
    /// imports and inherits edges, at most `opts.max_depth` (default 12)
    /// hops. Errors name the end at fault ("from" or "to").
    pub fn path_between(
        &self,
        root: Option<&str>,
        from: &NodeRef,
        to: &NodeRef,
        opts: &TraversalOpts,
    ) -> Result<PathResult, String> {
        let index = GraphIndex::new(self.code_graph(root));
        let start = index
            .resolve(root, from)
            .map_err(|e| format!("from: {e}"))?
            .id
            .clone();
        let end = index
            .resolve(root, to)
            .map_err(|e| format!("to: {e}"))?
            .id
            .clone();
        let hops = opts.max_depth.unwrap_or(DEFAULT_PATH_HOPS);
        let mut result = PathResult {
            from: start.clone(),
            to: end.clone(),
            found: false,
            steps: Vec::new(),
            possible_path_exists: false,
        };
        match search(&index, &start, &end, hops, opts.include_possible) {
            Some(chain) => {
                result.found = true;
                result.steps = chain
                    .into_iter()
                    .map(|e| step_of(&index, e))
                    .collect::<Result<_, _>>()?;
            }
            None if !opts.include_possible => {
                result.possible_path_exists = search(&index, &start, &end, hops, true).is_some();
            }
            None => {}
        }
        Ok(result)
    }
}
