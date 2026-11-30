//! `affected`: the reverse transitive closure of a node, built from the same
//! one-shot graph index as `flow`. Walks calls, references, imports and
//! inherits edges backwards (never contains), keeping each node at its
//! minimum depth.

use std::collections::{BTreeMap, VecDeque};

use crate::affected_types::{Affected, AffectedFile, AffectedNode};
use crate::code_graph_types::{Confidence, Edge, EdgeKind};
use crate::flow::{confidence_label, kind_label};
use crate::flow_graph::{GraphIndex, NodeRef, TraversalOpts};
use crate::Agent;

const DEFAULT_DEPTH: usize = 5;
const DEFAULT_NODES: usize = 200;
const KINDS: [EdgeKind; 4] = [
    EdgeKind::Calls,
    EdgeKind::References,
    EdgeKind::Imports,
    EdgeKind::Inherits,
];

/// Dependent id to its depth and the edge toward the target that found it.
type Reached = BTreeMap<String, (usize, Edge)>;

// breadth first over incoming edges, so the first time a node is reached is
// at its minimum depth; edge lists are sorted, so the evidence is stable
fn reverse_walk(index: &GraphIndex, start: &str, possible: bool, max_depth: usize) -> Reached {
    let mut reached = Reached::new();
    let mut queue = VecDeque::from([(start.to_string(), 0)]);
    while let Some((id, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        let edges = index
            .incoming(&id)
            .iter()
            .filter(|e| KINDS.contains(&e.kind))
            .filter(|e| possible || e.confidence == Confidence::Exact);
        for e in edges {
            if e.from == start {
                continue;
            }
            match reached.get_mut(&e.from) {
                None => {
                    reached.insert(e.from.clone(), (depth + 1, e.clone()));
                    queue.push_back((e.from.clone(), depth + 1));
                }
                // an exact edge beats a name-only one found at the same depth
                Some((d, old))
                    if *d == depth + 1
                        && old.confidence == Confidence::Possible
                        && e.confidence == Confidence::Exact =>
                {
                    *old = e.clone();
                }
                Some(_) => {}
            }
        }
    }
    reached
}

impl Agent {
    /// Everything that depends on the node `target` names. `opts.max_depth`
    /// defaults to 5 and `opts.max_nodes` to 200 (the deepest nodes are
    /// dropped first); possible edges are walked only with
    /// `opts.include_possible`, otherwise the dependents they would add are
    /// counted in `possible_extra`.
    pub fn affected(
        &self,
        root: Option<&str>,
        target: &NodeRef,
        opts: &TraversalOpts,
    ) -> Result<Affected, String> {
        let index = GraphIndex::new(self.code_graph(root));
        let start = index.resolve(root, target)?.id.clone();
        let max_depth = opts.max_depth.unwrap_or(DEFAULT_DEPTH);
        let reached = reverse_walk(&index, &start, opts.include_possible, max_depth);
        let possible_extra = if opts.include_possible {
            0
        } else {
            reverse_walk(&index, &start, true, max_depth).len() - reached.len()
        };

        // (path, node) pairs, so the sort and the grouping need no lookups
        let mut nodes: Vec<(String, AffectedNode)> = Vec::new();
        for (id, (depth, e)) in &reached {
            let n = index
                .node(id)
                .ok_or_else(|| format!("graph edge points at unknown node {id}"))?;
            nodes.push((
                n.path.clone(),
                AffectedNode {
                    id: n.id.clone(),
                    kind: n.kind.clone(),
                    name: n.name.clone(),
                    line: n.line,
                    depth: *depth,
                    edge: kind_label(e.kind).to_string(),
                    confidence: confidence_label(e.confidence).to_string(),
                    evidence_path: e.path.clone(),
                    evidence_line: e.line,
                    evidence_column: e.column,
                },
            ));
        }
        nodes.sort_by(|(pa, a), (pb, b)| {
            (a.depth, pa, a.line, &a.id).cmp(&(b.depth, pb, b.line, &b.id))
        });

        let cap = opts.max_nodes.unwrap_or(DEFAULT_NODES);
        let omitted = nodes.len().saturating_sub(cap);
        nodes.truncate(cap);
        let shown = nodes.len();

        let mut groups: BTreeMap<String, Vec<AffectedNode>> = BTreeMap::new();
        for (path, n) in nodes {
            groups.entry(path).or_default().push(n);
        }
        let files = groups
            .into_iter()
            .map(|(path, nodes)| AffectedFile { path, nodes })
            .collect();
        Ok(Affected {
            target: start,
            files,
            shown,
            omitted,
            possible_extra,
        })
    }
}
