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
mod code_graph_filter;
mod code_graph_types;
pub mod codemap;
mod codemap_clusters;
mod codemap_hubs;
mod codemap_rollup;
mod codemap_sections;
mod dead_code;
mod dead_code_export_from;
mod dead_code_facts;
mod dead_code_files;
mod dead_code_imports;
mod dead_code_mdx;
mod dead_code_namespace;
mod dead_code_py_alias;
mod dead_code_reach;
mod dead_code_reexports;
mod entry_points;
mod entry_points_dist;
mod entry_points_django;
mod entry_points_go;
mod entry_points_manifest;
mod entry_points_python;
mod entry_points_rust;
mod entry_points_scan;
mod entry_points_scripts;
mod entry_points_ts;
mod explain;
mod explain_types;
mod flow;
mod flow_graph;
mod graph_html;
pub mod graph_layout;
mod graph_script;
mod lookup;
pub mod manifest;
mod map_interim;
pub mod map_page;
mod map_report;
mod map_report_lines;
mod problems;
mod problems_cycles;
mod problems_edges;
mod problems_hot;
mod route;
pub mod types;
mod walk;

pub use affected_types::{Affected, AffectedFile, AffectedNode};
pub use agent::Agent;
pub use code_graph_filter::GraphCounts;
pub use code_graph_types::{CodeGraph, Confidence, Edge, EdgeKind, Node};
pub use codemap_clusters::Cluster;
pub use codemap_hubs::Hubs;
pub use dead_code::DeadFinding;
pub use entry_points::EntryPoint;
pub use explain_types::{Breakdown, Explanation, Link, UseGroup};
pub use flow::{Flow, FlowStep, Hop, DEFAULT_FLOW_DEPTH};
pub use flow_graph::{NodeRef, TraversalOpts};
pub use map_report::MAP_REPORT_MAX_CHARS;
pub use problems::Problem;
pub use route::{PathResult, PathStep};
pub use types::{
    DefInfo, DependencyReport, DiagnosticInfo, EditReport, FileSummary, Location, ProjectOverview,
    SymbolContext, SymbolSummary,
};
