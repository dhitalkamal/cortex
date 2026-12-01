//! http calls in go files: `net/http` package functions (`http.Get`,
//! `http.NewRequest`, ...) and the same methods on an `http.Client`.

use tree_sitter::Node;

use super::go_scope::{client_names, http_name, Ctx};
use super::go_value::{eval, literal};
use super::url::{normalize, Part};
use super::{nodes_of_kind, text, HttpCall, Unit};

const METHOD_CONSTS: [&str; 9] = [
    "Get", "Head", "Post", "Put", "Patch", "Delete", "Connect", "Options", "Trace",
];

/// Every call found in `units`, in file then source order.
pub fn detect_go(units: &[Unit]) -> Vec<HttpCall> {
    let ctx = Ctx::new(units);
    let mut out = Vec::new();
    for unit in units {
        let Some(pkg) = http_name(unit) else {
            continue;
        };
        let clients = client_names(unit, &pkg);
        for call in nodes_of_kind(unit, "call_expression") {
            if let Some(found) = call_at(&ctx, unit, call, &pkg, &clients) {
                out.push(found);
            }
        }
    }
    out
}

fn call_at<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    call: Node<'a>,
    pkg: &str,
    clients: &std::collections::HashSet<String>,
) -> Option<HttpCall> {
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "selector_expression" {
        return None;
    }
    let operand = callee.child_by_field_name("operand")?;
    if operand.kind() != "identifier" {
        return None;
    }
    let owner = text(unit, operand);
    let func = text(unit, callee.child_by_field_name("field")?);
    let is_pkg = owner == pkg;
    if !is_pkg && !clients.contains(owner) {
        return None;
    }
    let list = call.child_by_field_name("arguments")?;
    let mut cur = list.walk();
    let args: Vec<Node> = list
        .named_children(&mut cur)
        .filter(|n| n.kind() != "comment")
        .collect();
    let (method, url_node) = match func {
        "Get" | "Head" => (func.to_uppercase(), *args.first()?),
        "Post" | "PostForm" => ("POST".to_string(), *args.first()?),
        "NewRequest" if is_pkg => (method_of(ctx, unit, *args.first()?, pkg)?, *args.get(1)?),
        "NewRequestWithContext" if is_pkg => {
            (method_of(ctx, unit, *args.get(1)?, pkg)?, *args.get(2)?)
        }
        _ => return None,
    };
    let parts: Vec<Part> = eval(ctx, unit, url_node, 0);
    let tpl = normalize(&parts)?;
    let at = call.start_position();
    Some(HttpCall {
        method,
        path_template: tpl.text,
        host: tpl.host,
        raw: text(unit, url_node).to_string(),
        path: unit.path.clone(),
        line: at.row + 1,
        column: at.column + 1,
        confidence: if tpl.exact { "exact" } else { "possible" },
        client: "net/http".to_string(),
    })
}

/// A method given as a literal, a package constant, or a local constant.
fn method_of<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>, pkg: &str) -> Option<String> {
    if node.kind() == "selector_expression" {
        let owner = node.child_by_field_name("operand")?;
        let field = text(unit, node.child_by_field_name("field")?);
        let name = field.strip_prefix("Method")?;
        if text(unit, owner) == pkg && METHOD_CONSTS.contains(&name) {
            return Some(name.to_uppercase());
        }
        return None;
    }
    Some(literal(ctx, unit, node)?.to_uppercase())
}
