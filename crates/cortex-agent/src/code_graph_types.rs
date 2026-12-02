use serde::Serialize;

/// The whole project as typed nodes and evidence-carrying edges. Built only
/// from links the engine already resolves; see `Agent::code_graph`.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct CodeGraph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Name-only member uses with too many candidate targets to draw edges.
    pub ambiguous: Vec<AmbiguousUse>,
}

/// A use of a member name that matched more candidates than the graph will
/// guess at; no possible edges are emitted for it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AmbiguousUse {
    /// Node id of the def (or file) containing the use.
    pub from: String,
    pub name: String,
    pub candidates: usize,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

impl AmbiguousUse {
    pub(crate) fn key(&self) -> (&str, usize, usize, &str, &str) {
        (&self.path, self.line, self.column, &self.from, &self.name)
    }
}

/// A file (`id` is its path) or a definition (`id` is `path#name@line`).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    /// `file`, or the definition's kind label (function, method, class, ...)
    pub kind: String,
    pub name: String,
    pub path: String,
    pub line: usize,
    pub public: bool,
    /// The owning type of a method or field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
}

/// One link between two nodes and the place that proves it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub confidence: Confidence,
    /// File of the evidence: the use site, import line or heritage clause.
    pub path: String,
    pub line: usize,
    pub column: usize,
}

// variants are in the order of their lowercase names: the derived Ord is the
// string order the edge sort is specified in
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    Calls,
    Contains,
    Imports,
    Inherits,
    References,
}

/// `Exact` when the engine resolved the target precisely, `Possible` for a
/// name-only member match (what find_usages tags "maybe").
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Exact,
    Possible,
}

impl Edge {
    // the order edges are sorted and deduplicated in
    pub(crate) fn key(&self) -> (&str, &str, EdgeKind, &str, usize, usize, Confidence) {
        (
            &self.from,
            &self.to,
            self.kind,
            &self.path,
            self.line,
            self.column,
            self.confidence,
        )
    }
}
