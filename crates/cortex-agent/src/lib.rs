//! The AI-native surface over the Cortex engine — the same semantic graph the
//! human window renders, exposed as agent-callable tools. See VISION.md.

mod affected;
mod affected_types;
pub mod agent;
mod agent_edit;
mod agent_load;
mod agent_member;
mod agent_nav;
mod agent_save;
mod code_graph;
mod code_graph_edges;
mod code_graph_types;
pub mod codemap;
mod codemap_clusters;
mod codemap_hubs;
mod codemap_rollup;
mod codemap_sections;
mod explain;
mod explain_types;
mod flow;
mod flow_graph;
mod graph_html;
pub mod graph_layout;
mod graph_script;
mod lookup;
pub mod manifest;
mod route;
pub mod types;
mod walk;

pub use affected_types::{Affected, AffectedFile, AffectedNode};
pub use agent::Agent;
pub use code_graph_types::{CodeGraph, Confidence, Edge, EdgeKind, Node};
pub use codemap_clusters::Cluster;
pub use codemap_hubs::Hubs;
pub use explain_types::{Breakdown, Explanation, Link, UseGroup};
pub use flow::{Flow, FlowStep, Hop, DEFAULT_FLOW_DEPTH};
pub use flow_graph::{NodeRef, TraversalOpts};
pub use route::{PathResult, PathStep};
pub use types::{
    DefInfo, DependencyReport, DiagnosticInfo, EditReport, FileSummary, Location, ProjectOverview,
    SymbolContext, SymbolSummary,
};
