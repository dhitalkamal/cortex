// shared helpers for the path_* tests: build a PathResult from inline sources
// and write expected steps compactly.
#![allow(dead_code)]

use cortex_agent::{Agent, NodeRef, PathResult, PathStep, TraversalOpts};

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

pub fn opts(possible: bool, depth: Option<usize>) -> TraversalOpts {
    TraversalOpts {
        include_possible: possible,
        max_depth: depth,
        max_nodes: None,
    }
}

// default options: exact edges only, default depth.
pub fn path_of(files: &[(&str, &str)], from: &NodeRef, to: &NodeRef) -> Result<PathResult, String> {
    open_all(files).path_between(None, from, to, &TraversalOpts::default())
}

// a step to a def ("path#name@line", kind given) or to a file (no '#'); the
// evidence is where the edge is proved.
pub fn step(
    id: &str,
    kind: &str,
    edge: &str,
    conf: &str,
    evidence: (&str, usize, usize),
) -> PathStep {
    let (path, name, line) = match id.split_once('#') {
        Some((path, rest)) => {
            let (name, line) = rest.rsplit_once('@').expect("def id");
            (path, name, line.parse().unwrap())
        }
        None => (id, id, 1),
    };
    PathStep {
        id: id.to_string(),
        kind: kind.to_string(),
        name: name.to_string(),
        path: path.to_string(),
        line,
        edge: edge.to_string(),
        confidence: conf.to_string(),
        evidence_path: evidence.0.to_string(),
        evidence_line: evidence.1,
        evidence_column: evidence.2,
    }
}

pub fn found(from: &str, to: &str, steps: Vec<PathStep>) -> PathResult {
    PathResult {
        from: from.to_string(),
        to: to.to_string(),
        found: true,
        steps,
        possible_path_exists: false,
    }
}

pub fn not_found(from: &str, to: &str, possible_path_exists: bool) -> PathResult {
    PathResult {
        from: from.to_string(),
        to: to.to_string(),
        found: false,
        steps: vec![],
        possible_path_exists,
    }
}

// ids of the steps, in order.
pub fn step_ids(r: &PathResult) -> Vec<&str> {
    r.steps.iter().map(|s| s.id.as_str()).collect()
}
