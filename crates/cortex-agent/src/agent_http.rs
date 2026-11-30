//! Http calls and routes for the agent: the engine's results narrowed to one
//! project root.

use cortex_core::http::{HttpCall, HttpRoute};

use crate::agent::Agent;

impl Agent {
    /// Outgoing http calls found in loaded files under `root`, ordered by
    /// path, line and column.
    pub fn http_calls(&self, root: &str) -> Vec<HttpCall> {
        let mut calls = self.engine.http_calls();
        calls.retain(|c| c.path.starts_with(root));
        calls
    }

    /// Routes registered by loaded files under `root`, ordered by path, line
    /// and column.
    pub fn http_routes(&self, root: &str) -> Vec<HttpRoute> {
        let mut routes = self.engine.http_routes();
        routes.retain(|r| r.path.starts_with(root));
        routes
    }
}
