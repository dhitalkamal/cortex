//! composing routes through mounts, independent of language: nodes (a router,
//! blueprint or group) own routes, edges mount one node under another at a
//! prefix, and expansion writes every route with the prefixes above it.

use super::url::{normalize, Part};
use super::HttpRoute;

// mounts nested deeper than this are cut: real apps stay far below, and it
// stops a cycle
const MAX_DEPTH: usize = 16;
// a node mounted many times at many levels multiplies its routes
const MAX_ROUTES: usize = 100_000;

struct Node {
    base: String,
    routes: Vec<HttpRoute>,
}

struct Edge {
    child: usize,
    prefix: String,
}

#[derive(Default)]
pub(crate) struct Mounts {
    nodes: Vec<Node>,
    /// mounts by parent node
    edges: Vec<Vec<Edge>>,
}

/// Put `tail` after `prefix` as one normalized path.
pub(crate) fn join(prefix: &str, tail: &str) -> String {
    let parts = [
        Part::Lit(prefix.to_string()),
        Part::Lit("/".to_string()),
        Part::Lit(tail.to_string()),
    ];
    normalize(&parts).map_or_else(|| tail.to_string(), |t| t.text)
}

impl Mounts {
    /// A new node whose own routes all sit under `base`; its id.
    pub(crate) fn node(&mut self, base: String) -> usize {
        self.nodes.push(Node {
            base,
            routes: Vec::new(),
        });
        self.edges.push(Vec::new());
        self.nodes.len() - 1
    }

    pub(crate) fn route(&mut self, node: usize, route: HttpRoute) {
        if let Some(n) = self.nodes.get_mut(node) {
            n.routes.push(route);
        }
    }

    pub(crate) fn mount(&mut self, parent: usize, child: usize, prefix: String) {
        if child < self.nodes.len() {
            if let Some(e) = self.edges.get_mut(parent) {
                e.push(Edge { child, prefix });
            }
        }
    }

    /// Every route with its mount prefixes. A node nobody mounts keeps its own
    /// paths; one mounted twice appears once per mount.
    pub(crate) fn expand(&self) -> Vec<HttpRoute> {
        let count = self.nodes.len();
        let mut mounted = vec![false; count];
        for e in self.edges.iter().flatten() {
            mounted[e.child] = true;
        }
        let mut out = Vec::new();
        let mut seen = vec![false; count];
        // nodes only reachable through a cycle start last, bare
        let starts = (0..count).filter(|i| !mounted[*i]).chain(0..count);
        for start in starts {
            if seen[start] {
                continue;
            }
            let mut stack = vec![(start, String::new(), 0usize)];
            while let Some((id, prefix, depth)) = stack.pop() {
                seen[id] = true;
                let here = join(&prefix, &self.nodes[id].base);
                for r in &self.nodes[id].routes {
                    if out.len() >= MAX_ROUTES {
                        return out;
                    }
                    let mut r = r.clone();
                    r.path_template = join(&here, &r.path_template);
                    out.push(r);
                }
                if depth >= MAX_DEPTH {
                    continue;
                }
                for e in self.edges[id].iter().rev() {
                    stack.push((e.child, join(&here, &e.prefix), depth + 1));
                }
            }
        }
        out
    }
}
