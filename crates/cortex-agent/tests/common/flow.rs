// shared helpers for the flow_* tests: build a Flow from inline sources and
// write expected trees compactly.
#![allow(dead_code)]

use cortex_agent::{Agent, Flow, FlowStep, Hop, NodeRef, TraversalOpts};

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

// default options, calls only.
pub fn flow_of(files: &[(&str, &str)], from: &NodeRef) -> Result<Flow, String> {
    open_all(files).flow(None, from, false, &TraversalOpts::default())
}

pub fn hop(kind: &str, conf: &str, path: &str, line: usize, column: usize) -> Hop {
    Hop {
        kind: kind.to_string(),
        confidence: conf.to_string(),
        path: path.to_string(),
        line,
        column,
    }
}

// a step; the id is "path#name@line" so path, name and line come from it.
pub fn step(id: &str, kind: &str, via: Option<Hop>, children: Vec<FlowStep>) -> FlowStep {
    let (path, rest) = id.split_once('#').expect("def id");
    let (name, line) = rest.rsplit_once('@').expect("def id");
    FlowStep {
        id: id.to_string(),
        kind: kind.to_string(),
        name: name.to_string(),
        path: path.to_string(),
        line: line.parse().unwrap(),
        via,
        cycle: false,
        children,
    }
}

pub fn cycle_step(id: &str, kind: &str, via: Hop) -> FlowStep {
    FlowStep {
        cycle: true,
        ..step(id, kind, Some(via), vec![])
    }
}

pub fn flow(root: FlowStep, shown: usize, omitted: usize, possible_hidden: usize) -> Flow {
    Flow {
        root,
        shown,
        omitted,
        possible_hidden,
    }
}

// ids in depth-first order.
pub fn ids(flow: &Flow) -> Vec<String> {
    fn walk(s: &FlowStep, out: &mut Vec<String>) {
        out.push(s.id.clone());
        for c in &s.children {
            walk(c, out);
        }
    }
    let mut out = Vec::new();
    walk(&flow.root, &mut out);
    out
}
