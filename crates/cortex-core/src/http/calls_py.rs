//! http calls in python files: `requests` and `httpx` module functions, and
//! methods on `httpx.Client` / `AsyncClient` / `requests.Session` objects
//! bound in the same file.

use tree_sitter::Node;

use super::py_scope::{instances, kwarg, modules, Ctx};
use super::py_value::{eval, literal};
use super::url::{join_base, normalize, Part};
use super::{nodes_of_kind, text, HttpCall, Unit};

const VERBS: [&str; 7] = ["get", "post", "put", "patch", "delete", "head", "options"];

/// Every call found in `units`, in file then source order.
pub fn detect_py(units: &[Unit]) -> Vec<HttpCall> {
    let ctx = Ctx::new(units);
    let mut out = Vec::new();
    for unit in units {
        let mods = modules(unit);
        let insts = instances(unit, &mods);
        for call in nodes_of_kind(unit, "call") {
            if let Some(found) = call_at(&ctx, unit, call, &mods, &insts) {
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
    mods: &std::collections::HashMap<String, &'static str>,
    insts: &std::collections::HashMap<String, super::py_scope::Instance<'a>>,
) -> Option<HttpCall> {
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "attribute" {
        return None;
    }
    let obj = callee.child_by_field_name("object")?;
    if obj.kind() != "identifier" {
        return None;
    }
    let name = text(unit, obj);
    let attr = text(unit, callee.child_by_field_name("attribute")?);
    let (client, base) = match (mods.get(name), insts.get(name)) {
        (Some(c), _) => (*c, Vec::new()),
        (None, Some(inst)) => (
            inst.client,
            inst.base.map_or(Vec::new(), |b| eval(ctx, unit, b, 0)),
        ),
        (None, None) => return None,
    };
    let args = call.child_by_field_name("arguments")?;
    let mut cur = args.walk();
    let all: Vec<Node> = args
        .named_children(&mut cur)
        .filter(|n| n.kind() != "comment")
        .collect();
    // a splat can hide any argument, so positions are no longer reliable
    if all
        .iter()
        .any(|n| matches!(n.kind(), "list_splat" | "dictionary_splat"))
    {
        return None;
    }
    let pos: Vec<Node> = all
        .iter()
        .copied()
        .filter(|n| n.kind() != "keyword_argument")
        .collect();
    let (method, url_node) = if let Some(v) = VERBS.iter().find(|v| **v == attr) {
        let url = pos.first().copied().or_else(|| kwarg(unit, call, "url"))?;
        (v.to_uppercase(), url)
    } else if attr == "request" {
        let m = pos
            .first()
            .copied()
            .or_else(|| kwarg(unit, call, "method"))?;
        let url = pos.get(1).copied().or_else(|| kwarg(unit, call, "url"))?;
        (literal(ctx, unit, m)?.to_uppercase(), url)
    } else {
        return None;
    };
    let parts: Vec<Part> = join_base(&base, &eval(ctx, unit, url_node, 0));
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
        client: client.to_string(),
    })
}
