//! Http calls for the agent: the engine's calls narrowed to one project root.

use cortex_core::http::HttpCall;

use crate::agent::Agent;

impl Agent {
    /// Outgoing http calls found in loaded files under `root`, ordered by
    /// path, line and column.
    pub fn http_calls(&self, root: &str) -> Vec<HttpCall> {
        let mut calls = self.engine.http_calls();
        calls.retain(|c| c.path.starts_with(root));
        calls
    }
}
