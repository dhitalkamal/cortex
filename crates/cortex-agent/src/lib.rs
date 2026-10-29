//! The AI-native surface over the Cortex engine — the same semantic graph the
//! human window renders, exposed as agent-callable tools. See VISION.md.

pub mod agent;
pub mod codemap;
mod codemap_rollup;
pub mod manifest;
pub mod types;
mod walk;

pub use agent::Agent;
pub use types::{
    DefInfo, DependencyReport, DiagnosticInfo, EditReport, FileSummary, Location, ProjectOverview,
    SymbolContext, SymbolSummary,
};
