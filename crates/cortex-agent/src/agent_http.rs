//! Http calls and routes for the agent: the engine's results narrowed to one
//! project root.

use cortex_core::http::{link, HttpCall, HttpLinks, HttpRoute};

use crate::agent::Agent;
use crate::root_scope::below_root;

impl Agent {
    /// Outgoing http calls found in loaded files under `root`, ordered by
    /// path, line and column.
    pub fn http_calls(&self, root: &str) -> Vec<HttpCall> {
        let mut calls = self.engine.http_calls();
        calls.retain(|c| below_root(root, &c.path).is_some());
        calls
    }

    /// Routes registered by loaded files under `root`, ordered by path, line
    /// and column.
    pub fn http_routes(&self, root: &str) -> Vec<HttpRoute> {
        let mut routes = self.engine.http_routes();
        routes.retain(|r| below_root(root, &r.path).is_some());
        routes
    }

    /// Calls matched to routes, both from loaded files under `root`.
    pub fn http_links(&self, root: &str) -> HttpLinks {
        self.http_links_in(root, root)
    }

    /// Calls from loaded files under `calls_root` matched to the routes of
    /// loaded files under `routes_root`.
    pub fn http_links_in(&self, calls_root: &str, routes_root: &str) -> HttpLinks {
        link(&self.http_calls(calls_root), &self.http_routes(routes_root))
    }

    /// Whether any loaded file lives under `root`.
    pub fn has_files_under(&self, root: &str) -> bool {
        self.engine
            .has_path_where(|p| below_root(root, p).is_some())
    }

    /// Calls from this agent under `root` matched to the routes of a backend
    /// agent under `backend_root`.
    pub fn http_links_across(&self, root: &str, backend: &Agent, backend_root: &str) -> HttpLinks {
        link(&self.http_calls(root), &backend.http_routes(backend_root))
    }
}
