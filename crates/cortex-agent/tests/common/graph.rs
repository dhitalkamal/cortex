// shared helpers for the code_graph_* tests. the graph is read through its
// serde_json form so the tests pin the wire shape (lowercase kinds, omitted
// container) and do not depend on the rust names of the enums.
#![allow(dead_code)]

use cortex_agent::Agent;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct E {
    pub from: String,
    pub to: String,
    pub kind: String,
    pub conf: String,
    pub path: String,
    pub line: usize,
    pub col: usize,
}

pub struct G {
    pub json: Value,
}

// opens in-memory files (relative paths are kept as given by the engine).
pub fn open_all(files: &[(&str, &str)]) -> Agent {
    let mut agent = Agent::new();
    for (path, text) in files {
        agent.open(path, text);
    }
    agent
}

pub fn graph(agent: &Agent, root: Option<&str>) -> G {
    let graph = agent.code_graph(root);
    G {
        json: serde_json::to_value(&graph).unwrap(),
    }
}

// 1-based (line, column) of the nth (0-based) occurrence of `needle`.
pub fn pos(src: &str, needle: &str, nth: usize) -> (usize, usize) {
    let byte = src
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("{needle:?} #{nth} not in source"))
        .0;
    let before = &src[..byte];
    let line = before.matches('\n').count() + 1;
    let col = byte - before.rfind('\n').map_or(0, |i| i + 1) + 1;
    (line, col)
}

impl G {
    pub fn node_json(&self) -> &Vec<Value> {
        self.json["nodes"].as_array().expect("nodes array")
    }

    pub fn node(&self, id: &str) -> Option<&Value> {
        self.node_json().iter().find(|n| n["id"] == id)
    }

    pub fn ids(&self) -> Vec<String> {
        self.node_json()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    }

    pub fn edges(&self) -> Vec<E> {
        self.json["edges"]
            .as_array()
            .expect("edges array")
            .iter()
            .map(|e| E {
                from: e["from"].as_str().unwrap().to_string(),
                to: e["to"].as_str().unwrap().to_string(),
                kind: e["kind"].as_str().unwrap().to_string(),
                conf: e["confidence"].as_str().unwrap().to_string(),
                path: e["path"].as_str().unwrap().to_string(),
                line: e["line"].as_u64().unwrap() as usize,
                col: e["column"].as_u64().unwrap() as usize,
            })
            .collect()
    }

    pub fn of_kind(&self, kind: &str) -> Vec<E> {
        self.edges()
            .into_iter()
            .filter(|e| e.kind == kind)
            .collect()
    }

    // true when this exact edge exists.
    pub fn has(
        &self,
        from: &str,
        to: &str,
        kind: &str,
        conf: &str,
        at: (&str, usize, usize),
    ) -> bool {
        self.edges().iter().any(|e| {
            (
                e.from.as_str(),
                e.to.as_str(),
                e.kind.as_str(),
                e.conf.as_str(),
            ) == (from, to, kind, conf)
                && (e.path.as_str(), e.line, e.col) == at
        })
    }

    // asserts the edge exists, printing every edge between the two nodes if not.
    pub fn expect(&self, from: &str, to: &str, kind: &str, conf: &str, at: (&str, usize, usize)) {
        assert!(
            self.has(from, to, kind, conf, at),
            "missing {kind}/{conf} edge {from} -> {to} at {at:?}; edges from {from}: {:#?}",
            self.edges()
                .iter()
                .filter(|e| e.from == from)
                .collect::<Vec<_>>()
        );
    }

    pub fn between(&self, from: &str, to: &str, kind: &str) -> Vec<E> {
        self.edges()
            .into_iter()
            .filter(|e| e.from == from && e.to == to && e.kind == kind)
            .collect()
    }
}
