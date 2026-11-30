// shared helpers for the affected_* tests: build an Affected from inline
// sources and write expected nodes compactly.
#![allow(dead_code)]

use cortex_agent::{Affected, AffectedFile, AffectedNode, Agent, NodeRef, TraversalOpts};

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

pub fn opts(possible: bool, depth: Option<usize>, nodes: Option<usize>) -> TraversalOpts {
    TraversalOpts {
        include_possible: possible,
        max_depth: depth,
        max_nodes: nodes,
    }
}

// default options: exact edges only, default depth and cap.
pub fn affected_of(files: &[(&str, &str)], target: &NodeRef) -> Result<Affected, String> {
    open_all(files).affected(None, target, &TraversalOpts::default())
}

// a node at a def ("path#name@line", kind given) or a file (no '#'); the
// evidence is where the first-hop edge is proved.
pub fn node(
    id: &str,
    kind: &str,
    depth: usize,
    edge: &str,
    conf: &str,
    evidence: (&str, usize, usize),
) -> AffectedNode {
    let (name, line) = match id.split_once('#') {
        Some((_, rest)) => {
            let (name, line) = rest.rsplit_once('@').expect("def id");
            (name, line.parse().unwrap())
        }
        None => (id, 1),
    };
    AffectedNode {
        id: id.to_string(),
        kind: kind.to_string(),
        name: name.to_string(),
        line,
        depth,
        edge: edge.to_string(),
        confidence: conf.to_string(),
        evidence_path: evidence.0.to_string(),
        evidence_line: evidence.1,
        evidence_column: evidence.2,
    }
}

// an exact function node, the common case.
pub fn func(id: &str, depth: usize, edge: &str, evidence: (&str, usize, usize)) -> AffectedNode {
    node(id, "function", depth, edge, "exact", evidence)
}

pub fn group(path: &str, nodes: Vec<AffectedNode>) -> AffectedFile {
    AffectedFile {
        path: path.to_string(),
        nodes,
    }
}

// shown is the node count across all groups.
pub fn result(target: &str, files: Vec<AffectedFile>, omitted: usize, extra: usize) -> Affected {
    let shown = files.iter().map(|f| f.nodes.len()).sum();
    Affected {
        target: target.to_string(),
        files,
        shown,
        omitted,
        possible_extra: extra,
    }
}

pub fn empty(target: &str) -> Affected {
    result(target, vec![], 0, 0)
}

// all node ids in listing order.
pub fn node_ids(a: &Affected) -> Vec<&str> {
    a.files
        .iter()
        .flat_map(|f| f.nodes.iter().map(|n| n.id.as_str()))
        .collect()
}
