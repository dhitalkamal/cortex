//! `flow`: the forward call tree from a node. Breadth-first so a node cap
//! cuts the deepest levels first; children sorted by node id.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::code_graph_types::{Confidence, Edge, EdgeKind};
use crate::flow_graph::{GraphIndex, NodeRef, TraversalOpts};
use crate::Agent;

/// levels a flow walks below its start when `max_depth` is not given
pub const DEFAULT_FLOW_DEPTH: usize = 4;
const DEFAULT_NODES: usize = 200;

/// The edge that led to a step: its kind, confidence and evidence site.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Hop {
    pub kind: String,
    pub confidence: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

/// One node of the tree. `cycle` marks a node already on the path from the
/// root: shown, never expanded.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct FlowStep {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub path: String,
    pub line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<Hop>,
    pub cycle: bool,
    pub children: Vec<FlowStep>,
}

/// The tree plus how much was left out: `shown` steps, `omitted` children cut
/// by the node cap, `possible_hidden` name-only callees skipped.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Flow {
    pub root: FlowStep,
    pub shown: usize,
    pub omitted: usize,
    pub possible_hidden: usize,
}

// a step under construction; children are arena indices
struct Slot {
    step: FlowStep,
    parent: Option<usize>,
    depth: usize,
    children: Vec<usize>,
}

pub(crate) fn kind_label(k: EdgeKind) -> &'static str {
    match k {
        EdgeKind::Calls => "calls",
        EdgeKind::Contains => "contains",
        EdgeKind::Imports => "imports",
        EdgeKind::Inherits => "inherits",
        EdgeKind::References => "references",
    }
}

pub(crate) fn confidence_label(c: Confidence) -> &'static str {
    match c {
        Confidence::Exact => "exact",
        Confidence::Possible => "possible",
    }
}

fn hop(e: &Edge) -> Hop {
    Hop {
        kind: kind_label(e.kind).to_string(),
        confidence: confidence_label(e.confidence).to_string(),
        path: e.path.clone(),
        line: e.line,
        column: e.column,
    }
}

fn step_of(
    index: &GraphIndex,
    id: &str,
    via: Option<Hop>,
    cycle: bool,
) -> Result<FlowStep, String> {
    let n = index
        .node(id)
        .ok_or_else(|| format!("graph edge points at unknown node {id}"))?;
    Ok(FlowStep {
        id: n.id.clone(),
        kind: n.kind.clone(),
        name: n.name.clone(),
        path: n.path.clone(),
        line: n.line,
        via,
        cycle,
        children: Vec::new(),
    })
}

// the edges to follow from a node: the first one per callee, plus how many
// callees are reachable only through hidden possible edges
fn followed<'a>(
    index: &'a GraphIndex,
    id: &str,
    references: bool,
    possible: bool,
) -> (Vec<&'a Edge>, usize) {
    let mut taken: Vec<&Edge> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut hidden: BTreeSet<&str> = BTreeSet::new();
    for e in index.outgoing(id) {
        let wanted = e.kind == EdgeKind::Calls || (references && e.kind == EdgeKind::References);
        if !wanted {
            continue;
        }
        if e.confidence == Confidence::Possible && !possible {
            hidden.insert(&e.to);
        } else if seen.insert(&e.to) {
            taken.push(e);
        }
    }
    let hidden = hidden.iter().filter(|t| !seen.contains(**t)).count();
    (taken, hidden)
}

impl Agent {
    /// The call tree below `from`. `references` also follows plain uses of a
    /// definition; possible edges follow `opts.include_possible`.
    pub fn flow(
        &self,
        root: Option<&str>,
        from: &NodeRef,
        references: bool,
        opts: &TraversalOpts,
    ) -> Result<Flow, String> {
        let index = GraphIndex::new(self.code_graph(root));
        let start = index.resolve(root, from)?.id.clone();
        let max_depth = opts.max_depth.unwrap_or(DEFAULT_FLOW_DEPTH);
        let max_nodes = opts.max_nodes.unwrap_or(DEFAULT_NODES).max(1);

        let mut slots = vec![Slot {
            step: step_of(&index, &start, None, false)?,
            parent: None,
            depth: 0,
            children: Vec::new(),
        }];
        let (mut omitted, mut possible_hidden) = (0, 0);
        let mut next = 0;
        // slots grows while it is walked: a queue in discovery order
        while next < slots.len() {
            let at = next;
            next += 1;
            if slots[at].step.cycle || slots[at].depth >= max_depth {
                continue;
            }
            let (edges, hidden) = followed(
                &index,
                &slots[at].step.id,
                references,
                opts.include_possible,
            );
            possible_hidden += hidden;
            for e in edges {
                if slots.len() >= max_nodes {
                    omitted += 1;
                    continue;
                }
                let cycle = on_path(&slots, at, &e.to);
                let step = step_of(&index, &e.to, Some(hop(e)), cycle)?;
                let depth = slots[at].depth + 1;
                slots.push(Slot {
                    step,
                    parent: Some(at),
                    depth,
                    children: Vec::new(),
                });
                let child = slots.len() - 1;
                slots[at].children.push(child);
            }
        }
        let shown = slots.len();
        Ok(Flow {
            root: assemble(&mut slots, 0),
            shown,
            omitted,
            possible_hidden,
        })
    }
}

// whether `id` is the node at `slot` or one of its ancestors
fn on_path(slots: &[Slot], slot: usize, id: &str) -> bool {
    let mut cur = Some(slot);
    while let Some(i) = cur {
        if slots[i].step.id == id {
            return true;
        }
        cur = slots[i].parent;
    }
    false
}

fn assemble(slots: &mut [Slot], at: usize) -> FlowStep {
    let kids = std::mem::take(&mut slots[at].children);
    let children = kids.into_iter().map(|k| assemble(slots, k)).collect();
    let mut step = slots[at].step.clone();
    step.children = children;
    step
}
