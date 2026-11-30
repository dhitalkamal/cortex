//! Http calls and routes for the agent: the engine's results narrowed to one
//! project root.

use cortex_core::http::{link, HttpCall, HttpLinks, HttpRoute};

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

    /// Calls matched to routes, both from loaded files under `root`.
    pub fn http_links(&self, root: &str) -> HttpLinks {
        link(&self.http_calls(root), &self.http_routes(root))
    }

    /// Calls from this agent under `root` matched to the routes of a backend
    /// agent under `backend_root`.
    pub fn http_links_across(&self, root: &str, backend: &Agent, backend_root: &str) -> HttpLinks {
        link(&self.http_calls(root), &backend.http_routes(backend_root))
    }
}
