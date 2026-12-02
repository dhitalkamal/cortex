//! The result types of `explain`: the card of one node, its neighbours by
//! role, and the edge counts behind it.

use serde::Serialize;

use crate::code_graph_types::Node;

/// One neighbour of the explained node: the node it is, the edge that links
/// them (`calls`, `references`, `imports`, `inherits`) and where that edge is
/// proved. Dedup keeps the first evidence site per neighbour and edge kind.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub edge: String,
    pub confidence: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

/// The users of a node that live in one file. `count` includes users the
/// size cap dropped from `users`.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct UseGroup {
    pub path: String,
    pub count: usize,
    pub users: Vec<Link>,
}

/// How many neighbours the node has per direction and confidence, counted
/// before the size cap and before hiding possible edges.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Breakdown {
    pub incoming_exact: usize,
    pub incoming_possible: usize,
    pub outgoing_exact: usize,
    pub outgoing_possible: usize,
}

/// The card of one node. Sections are filled in the order used_by, uses,
/// imported_by, supertypes, subtypes until the cap is reached; `omitted`
/// counts entries dropped by the cap, `possible_hidden` name-only entries
/// left out because they were not asked for.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Explanation {
    pub node: Node,
    /// the definition's first line; none for a file
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    pub used_by: Vec<UseGroup>,
    pub uses: Vec<Link>,
    pub imported_by: Vec<Link>,
    pub supertypes: Vec<Link>,
    pub subtypes: Vec<Link>,
    pub confidence: Breakdown,
    pub omitted: usize,
    pub possible_hidden: usize,
}
