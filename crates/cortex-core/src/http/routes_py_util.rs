//! Small helpers shared by the python route detectors: framework lookup by
//! import, route path from parts, positional arguments and route rows.

use std::collections::HashMap;

use tree_sitter::Node;

use super::routes_py::Kind;
use super::url::{route_template, Part};
use super::{nodes_of_kind, text, HttpRoute, RouteHandler, Unit};

pub(super) fn kind_of(module: &str, name: &str) -> Option<Kind> {
    match (module, name) {
        ("flask", "Flask") => Some(Kind::Flask),
        ("flask", "Blueprint") => Some(Kind::Blueprint),
        ("fastapi", "FastAPI") => Some(Kind::FastApi),
        ("fastapi" | "fastapi.routing", "APIRouter") => Some(Kind::ApiRouter),
        (m, n) if m.starts_with("rest_framework") && n.ends_with("Router") => Some(Kind::Drf),
        _ => None,
    }
}

/// Local names bound by `import x` or `import x as y`, with the module.
pub(super) fn import_names(unit: &Unit) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for stmt in nodes_of_kind(unit, "import_statement") {
        let mut cur = stmt.walk();
        for item in stmt.children_by_field_name("name", &mut cur) {
            match item.kind() {
                "dotted_name" => {
                    out.insert(text(unit, item).to_string(), text(unit, item).to_string());
                }
                "aliased_import" => {
                    if let (Some(n), Some(a)) = (
                        item.child_by_field_name("name"),
                        item.child_by_field_name("alias"),
                    ) {
                        out.insert(text(unit, a).to_string(), text(unit, n).to_string());
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// A route path from parts; an empty path is the root.
pub(super) fn template(parts: Vec<Part>) -> Option<String> {
    if parts
        .iter()
        .all(|p| matches!(p, Part::Lit(s) if s.is_empty()))
    {
        return Some("/".to_string());
    }
    route_template(&parts)
}

/// The arguments of a call that are not keywords.
pub(super) fn positional<'a>(call: Node<'a>) -> Vec<Node<'a>> {
    let Some(args) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    let mut cur = args.walk();
    args.named_children(&mut cur)
        .filter(|n| !matches!(n.kind(), "keyword_argument" | "comment"))
        .collect()
}

/// A route found at `at`, registered in `unit`.
pub(super) fn make(
    unit: &Unit,
    at: Node,
    method: &str,
    template: String,
    handler: Option<RouteHandler>,
    framework: &str,
) -> HttpRoute {
    let p = at.start_position();
    HttpRoute {
        method: method.to_string(),
        path_template: template,
        handler,
        path: unit.path.clone(),
        line: p.row + 1,
        column: p.column + 1,
        framework: framework.to_string(),
    }
}

/// Ids of the functions around `node`, innermost first, so a name can be
/// looked up in each enclosing function before the module level.
pub(super) fn enclosing_fns(node: Node<'_>) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cur = node.parent();
    while let Some(n) = cur {
        if n.kind() == "function_definition" {
            out.push(n.id());
        }
        cur = n.parent();
    }
    out
}
