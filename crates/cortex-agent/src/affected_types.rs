//! The result types of `affected`: the nodes that depend on a target, grouped
//! by file.

use serde::Serialize;

/// One dependent of the target. `depth` is its shortest distance to the
/// target; `edge` and `confidence` describe its first hop (its own edge
/// toward the target) and the evidence fields say where that edge is proved.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct AffectedNode {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub line: usize,
    pub depth: usize,
    pub edge: String,
    pub confidence: String,
    pub evidence_path: String,
    pub evidence_line: usize,
    pub evidence_column: usize,
}

/// The dependents that live in one file, ordered by depth, line, then id.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct AffectedFile {
    pub path: String,
    pub nodes: Vec<AffectedNode>,
}

/// What breaks if the target changes. `shown` counts the listed nodes,
/// `omitted` those the size cap dropped (deepest first), and
/// `possible_extra` the dependents only name-only edges would add (zero when
/// they were already included).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Affected {
    pub target: String,
    pub files: Vec<AffectedFile>,
    pub shown: usize,
    pub omitted: usize,
    pub possible_extra: usize,
}
