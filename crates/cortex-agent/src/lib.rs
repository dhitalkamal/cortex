//! The AI-native surface over the Cortex engine — the same semantic graph the
//! human window renders, exposed as agent-callable tools. See VISION.md.

pub mod agent;
mod agent_edit;
mod agent_http;
mod agent_load;
mod agent_member;
mod agent_nav;
mod agent_save;
pub mod codemap;
mod codemap_clusters;
mod codemap_hubs;
mod codemap_rollup;
mod codemap_sections;
mod graph_html;
pub mod graph_layout;
mod graph_script;
mod lookup;
pub mod manifest;
pub mod types;
mod walk;

pub use agent::Agent;
pub use codemap_clusters::Cluster;
pub use codemap_hubs::Hubs;
pub use cortex_core::http::{HttpCall, HttpLink, HttpLinks, HttpRoute, RouteHandler};
pub use types::{
    DefInfo, DependencyReport, DiagnosticInfo, EditReport, FileSummary, Location, ProjectOverview,
    SymbolContext, SymbolSummary,
};
