//! Name helpers for edge kinds and confidences, plus filtering and tallying
//! of a `CodeGraph`.

use crate::code_graph_types::{CodeGraph, Confidence, EdgeKind};
use serde::Serialize;
use std::collections::BTreeMap;

/// Totals of a graph; every kind and confidence key is present, zeros included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GraphCounts {
    pub nodes: usize,
    pub edges: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub by_confidence: BTreeMap<String, usize>,
    pub ambiguous_uses: usize,
}

impl EdgeKind {
    /// Every kind, in the order of its lowercase name.
    pub const ALL: [EdgeKind; 5] = [
        EdgeKind::Calls,
        EdgeKind::Contains,
        EdgeKind::Imports,
        EdgeKind::Inherits,
        EdgeKind::References,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EdgeKind::Calls => "calls",
            EdgeKind::Contains => "contains",
            EdgeKind::Imports => "imports",
            EdgeKind::Inherits => "inherits",
            EdgeKind::References => "references",
        }
    }

    /// Exact lowercase names only.
    pub fn parse(name: &str) -> Option<EdgeKind> {
        EdgeKind::ALL.into_iter().find(|k| k.as_str() == name)
    }
}

impl Confidence {
    pub fn as_str(self) -> &'static str {
        match self {
            Confidence::Exact => "exact",
            Confidence::Possible => "possible",
        }
    }
}

impl CodeGraph {
    /// A copy with the edges narrowed; nodes, edge order and ambiguous uses
    /// are kept.
    pub fn filtered(&self, include_possible: bool, kinds: Option<&[EdgeKind]>) -> CodeGraph {
        let edges = self
            .edges
            .iter()
            .filter(|e| include_possible || e.confidence == Confidence::Exact)
            .filter(|e| kinds.is_none_or(|ks| ks.contains(&e.kind)))
            .cloned()
            .collect();
        CodeGraph {
            nodes: self.nodes.clone(),
            edges,
            ambiguous: self.ambiguous.clone(),
        }
    }

    pub fn counts(&self) -> GraphCounts {
        let mut by_kind: BTreeMap<String, usize> = EdgeKind::ALL
            .iter()
            .map(|k| (k.as_str().to_string(), 0))
            .collect();
        let mut by_confidence: BTreeMap<String, usize> = [Confidence::Exact, Confidence::Possible]
            .iter()
            .map(|c| (c.as_str().to_string(), 0))
            .collect();
        for e in &self.edges {
            *by_kind.entry(e.kind.as_str().to_string()).or_default() += 1;
            *by_confidence
                .entry(e.confidence.as_str().to_string())
                .or_default() += 1;
        }
        GraphCounts {
            nodes: self.nodes.len(),
            edges: self.edges.len(),
            by_kind,
            by_confidence,
            ambiguous_uses: self.ambiguous.len(),
        }
    }
}
