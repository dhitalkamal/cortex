//! http call detection: outgoing requests found in source files, as
//! (method, path template) rows that later steps match against routes. The
//! language-neutral url handling lives in `url`; each language adds a sibling.

mod calls_go;
mod calls_js;
mod calls_py;
mod go_scope;
mod go_value;
mod js_scope;
mod js_value;
mod link;
mod mounts;
mod py_scope;
mod py_value;
mod routes_go;
mod routes_go_chi;
mod routes_go_imports;
mod routes_go_reg;
mod routes_js;
mod routes_js_chain;
mod routes_js_model;
mod routes_next;
mod routes_py;
mod routes_py_deco;
mod routes_py_django;
mod routes_py_drf;
mod routes_py_util;
pub mod url;

use tree_sitter::{Node, Tree};

pub use calls_go::detect_go;
pub use calls_js::detect_js;
pub use calls_py::detect_py;
pub use link::{link, HttpLink, HttpLinks};
pub use routes_go::detect_routes_go;
pub use routes_js::detect_routes_js;
pub use routes_next::detect_next;
pub use routes_py::detect_routes_py;

/// One route a server registers. `path` is the file holding the registration;
/// `line` and `column` are 1-based and point at the start of the registering
/// expression (or the exported name, for file-based routing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRoute {
    /// upper-case method, or "ANY" when every method is accepted
    pub method: String,
    /// the full path with every parameter written as `{}`, mount prefixes applied
    pub path_template: String,
    /// the named function serving the route, when it can be resolved
    pub handler: Option<RouteHandler>,
    pub path: String,
    pub line: usize,
    pub column: usize,
    /// the framework the route was recognized by, e.g. "express" or "next-app"
    pub framework: String,
}

/// Where a route's handler is defined. `line` and `column` are 1-based and
/// point at the handler's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteHandler {
    pub name: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

/// One outgoing http call. `path` is the file it was found in; `line` and
/// `column` are 1-based and point at the start of the call expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpCall {
    pub method: String,
    /// the url path with every unknown part written as `{}`
    pub path_template: String,
    /// the authority (host[:port]) of an absolute http(s) url, also when it
    /// came from a client base; None for a relative one
    pub host: Option<String>,
    /// the url expression as written in the source
    pub raw: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
    /// "exact" when the whole url was known, "possible" when a part was a
    /// placeholder
    pub confidence: &'static str,
    /// "fetch", "axios", "ky", "requests", "httpx" or "net/http"
    pub client: String,
}

impl HttpCall {
    /// The template without its `?query` and `#fragment`.
    pub fn path_only(&self) -> &str {
        let end = self.path_template.find(['?', '#']);
        &self.path_template[..end.unwrap_or(self.path_template.len())]
    }

    /// The path segments left after dropping leading segments that are exactly
    /// `{}` (a variable base url), and whether any were dropped. None when
    /// nothing is left to go on or the first remaining segment is fused with
    /// a hole (`v{}`, `{}.json`): that says nothing about the route.
    pub fn linkable_segments(&self) -> Option<(Vec<&str>, bool)> {
        let all: Vec<&str> = self
            .path_only()
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        let holes = all.iter().take_while(|s| **s == "{}").count();
        let rest = all[holes..].to_vec();
        if rest.first().is_some_and(|s| s.contains("{}")) || (holes > 0 && rest.is_empty()) {
            return None;
        }
        Some((rest, holes > 0))
    }

    /// True when the call can be matched to a route: its first segment, after
    /// any leading variable-base holes, is fully literal.
    pub fn is_anchored(&self) -> bool {
        self.linkable_segments().is_some()
    }
}

/// A parsed source file handed to a detector.
pub struct Unit {
    pub path: String,
    pub text: String,
    pub tree: Tree,
}

/// Every node of `kind` in the tree, in source order.
pub(crate) fn nodes_of_kind<'a>(unit: &'a Unit, kind: &str) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut cur = unit.tree.walk();
    'walk: loop {
        if cur.node().kind() == kind {
            out.push(cur.node());
        }
        if cur.goto_first_child() {
            continue;
        }
        while !cur.goto_next_sibling() {
            if !cur.goto_parent() {
                break 'walk;
            }
        }
    }
    out
}

/// The source text of a node.
pub(crate) fn text<'a>(unit: &'a Unit, node: Node) -> &'a str {
    unit.text.get(node.byte_range()).unwrap_or("")
}
