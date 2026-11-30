// shared helpers for the explain_* tests: build an Explanation from inline
// sources and write expected links compactly.
#![allow(dead_code)]

use cortex_agent::{Agent, Breakdown, Explanation, Link, NodeRef, TraversalOpts, UseGroup};

pub fn open_all(files: &[(&str, &str)]) -> Agent {
    let mut agent = Agent::new();
    for (path, text) in files {
        agent.open(path, text);
    }
    agent
}

pub fn id(s: &str) -> NodeRef {
    NodeRef::Id(s.to_string())
}

pub fn at(path: &str, symbol: &str, line: Option<usize>) -> NodeRef {
    NodeRef::At {
        path: path.to_string(),
        symbol: Some(symbol.to_string()),
        line,
    }
}

pub fn file(path: &str) -> NodeRef {
    NodeRef::At {
        path: path.to_string(),
        symbol: None,
        line: None,
    }
}

pub fn opts(possible: bool, nodes: Option<usize>) -> TraversalOpts {
    TraversalOpts {
        include_possible: possible,
        max_depth: None,
        max_nodes: nodes,
    }
}

// default options: exact edges only, default cap.
pub fn explain_of(files: &[(&str, &str)], target: &NodeRef) -> Result<Explanation, String> {
    open_all(files).explain(None, target, &TraversalOpts::default())
}

// a link to a def ("path#name@line", kind given) or to a file (no '#').
// the evidence is where the edge is proved.
pub fn link(id: &str, kind: &str, edge: &str, conf: &str, evidence: (&str, usize, usize)) -> Link {
    let name = id
        .split_once('#')
        .map_or(id, |(_, rest)| rest.rsplit_once('@').expect("def id").0);
    Link {
        id: id.to_string(),
        kind: kind.to_string(),
        name: name.to_string(),
        edge: edge.to_string(),
        confidence: conf.to_string(),
        path: evidence.0.to_string(),
        line: evidence.1,
        column: evidence.2,
    }
}

pub fn func(id: &str, edge: &str, evidence: (&str, usize, usize)) -> Link {
    link(id, "function", edge, "exact", evidence)
}

pub fn group(path: &str, count: usize, users: Vec<Link>) -> UseGroup {
    UseGroup {
        path: path.to_string(),
        count,
        users,
    }
}

pub fn breakdown(
    in_exact: usize,
    in_possible: usize,
    out_exact: usize,
    out_possible: usize,
) -> Breakdown {
    Breakdown {
        incoming_exact: in_exact,
        incoming_possible: in_possible,
        outgoing_exact: out_exact,
        outgoing_possible: out_possible,
    }
}

// the entries a card lists, in the order the size cap fills them.
pub fn listed(e: &Explanation) -> usize {
    e.used_by.iter().map(|g| g.users.len()).sum::<usize>()
        + e.uses.len()
        + e.imported_by.len()
        + e.supertypes.len()
        + e.subtypes.len()
}
