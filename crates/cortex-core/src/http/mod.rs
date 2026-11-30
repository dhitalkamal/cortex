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
mod py_scope;
mod py_value;
pub mod url;

use tree_sitter::{Node, Tree};

pub use calls_go::detect_go;
pub use calls_js::detect_js;
pub use calls_py::detect_py;

/// One outgoing http call. `path` is the file it was found in; `line` and
/// `column` are 1-based and point at the start of the call expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpCall {
    pub method: String,
    /// the url path with every unknown part written as `{}`
    pub path_template: String,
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
