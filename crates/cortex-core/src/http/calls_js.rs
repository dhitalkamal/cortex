//! http calls in ts/js files: global `fetch`, and axios or ky used directly or
//! through an `axios.create` / `ky.create` instance (same file or imported).

use tree_sitter::Node;

use super::js_scope::{clients, fetch_shadowed, find_const, string_content, text, Ctx};
use super::js_value::{eval, literal};
use super::url::{join_base, normalize, Part};
use super::{HttpCall, Unit};

/// Every call found in `units`, in file then source order.
pub fn detect_js(units: &[Unit]) -> Vec<HttpCall> {
    let ctx = Ctx::new(units);
    let mut out = Vec::new();
    for unit in units {
        let shadowed = fetch_shadowed(unit);
        let local = clients(unit);
        let mut cur = unit.tree.walk();
        'walk: loop {
            let node = cur.node();
            if node.kind() == "call_expression" {
                if let Some(call) = call_at(&ctx, unit, node, shadowed, &local) {
                    out.push(call);
                }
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
    }
    out
}

/// What a callee is: the client, its base url (empty for none) and how the
/// request is spelled.
struct Target {
    client: &'static str,
    base: Vec<Part>,
    form: Form,
}

enum Form {
    Fetch,
    /// `client(url, opts)` or `client({ url, method })`
    Call,
    /// `client.get(url)` and friends
    Verb(&'static str),
    /// `client.request({ url, method })`
    Request,
}

fn verb(name: &str) -> Option<&'static str> {
    ["get", "post", "put", "patch", "delete", "head", "options"]
        .into_iter()
        .find(|v| *v == name)
}

fn call_at<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    call: Node<'a>,
    shadowed: bool,
    local: &std::collections::HashMap<String, &'static str>,
) -> Option<HttpCall> {
    let callee = call.child_by_field_name("function")?;
    let target = target_of(ctx, unit, callee, shadowed, local)?;
    let args: Vec<Node> = {
        let list = call.child_by_field_name("arguments")?;
        let mut cur = list.walk();
        list.named_children(&mut cur)
            .filter(|n| n.kind() != "comment")
            .collect()
    };
    let first = *args.first()?;
    let (method, url_node) = match target.form {
        Form::Verb(m) => (m.to_uppercase(), first),
        Form::Request => config_request(ctx, unit, first)?,
        Form::Fetch | Form::Call if first.kind() == "object" => config_request(ctx, unit, first)?,
        Form::Fetch | Form::Call => {
            let method = match args.get(1) {
                None => "GET".to_string(),
                Some(opts) if opts.kind() == "object" => method_of(ctx, unit, *opts)?,
                Some(_) => return None,
            };
            (method, first)
        }
    };
    let parts = join_base(&target.base, &eval(ctx, unit, url_node, 0));
    let tpl = normalize(&parts)?;
    let pos = call.start_position();
    Some(HttpCall {
        method,
        path_template: tpl.text,
        host: tpl.host,
        raw: text(unit, url_node).to_string(),
        path: unit.path.clone(),
        line: pos.row + 1,
        column: pos.column + 1,
        confidence: if tpl.exact { "exact" } else { "possible" },
        client: target.client.to_string(),
    })
}

fn target_of<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    callee: Node<'a>,
    shadowed: bool,
    local: &std::collections::HashMap<String, &'static str>,
) -> Option<Target> {
    let (obj, form) = match callee.kind() {
        "identifier" => {
            let name = text(unit, callee);
            if name == "fetch" && !shadowed {
                let base = Vec::new();
                return Some(Target {
                    client: "fetch",
                    base,
                    form: Form::Fetch,
                });
            }
            (callee, Form::Call)
        }
        "member_expression" => {
            let obj = callee.child_by_field_name("object")?;
            let prop = text(unit, callee.child_by_field_name("property")?);
            let form = match (verb(prop), prop) {
                (Some(v), _) => Form::Verb(v),
                (None, "request") => Form::Request,
                _ => return None,
            };
            (obj, form)
        }
        _ => return None,
    };
    if obj.kind() != "identifier" {
        return None;
    }
    let name = text(unit, obj);
    if let Some(client) = local.get(name) {
        return Some(Target {
            client,
            base: Vec::new(),
            form,
        });
    }
    let (inst_unit, value) = find_const(ctx, unit, name)?;
    let (client, base) = instance(ctx, inst_unit, value)?;
    Some(Target { client, base, form })
}

/// `axios.create({ baseURL })` or `ky.create({ prefixUrl })`: the client and
/// its base. None when the options cannot be read, so calls are skipped.
fn instance<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    value: Node<'a>,
) -> Option<(&'static str, Vec<Part>)> {
    if value.kind() != "call_expression" {
        return None;
    }
    let callee = value.child_by_field_name("function")?;
    let obj = callee.child_by_field_name("object")?;
    if callee.kind() != "member_expression"
        || text(unit, callee.child_by_field_name("property")?) != "create"
    {
        return None;
    }
    let client = *clients(unit).get(text(unit, obj))?;
    let key = if client == "ky" {
        "prefixUrl"
    } else {
        "baseURL"
    };
    let args = value.child_by_field_name("arguments")?;
    let Some(opts) = args.named_child(0) else {
        return Some((client, Vec::new()));
    };
    if opts.kind() != "object" {
        return None;
    }
    match prop(unit, opts, key)? {
        Some(node) => Some((client, eval(ctx, unit, node, 0))),
        None => Some((client, Vec::new())),
    }
}

/// `{ method, url }` config: the method (GET by default) and the url node.
fn config_request<'a>(ctx: &Ctx<'a>, unit: &'a Unit, obj: Node<'a>) -> Option<(String, Node<'a>)> {
    let url = prop(unit, obj, "url")??;
    Some((method_of(ctx, unit, obj)?, url))
}

/// The upper-cased `method` of an options object; GET when absent, None when
/// it is not a literal.
fn method_of<'a>(ctx: &Ctx<'a>, unit: &'a Unit, opts: Node<'a>) -> Option<String> {
    match prop(unit, opts, "method")? {
        None => Some("GET".to_string()),
        Some(node) => Some(literal(ctx, unit, node)?.to_uppercase()),
    }
}

/// Look up `key` in an object literal. The outer None means the object could
/// not be read (a spread, or the key given by shorthand); Some(None) means
/// the key is absent.
fn prop<'a>(unit: &'a Unit, obj: Node<'a>, key: &str) -> Option<Option<Node<'a>>> {
    let mut cur = obj.walk();
    for child in obj.named_children(&mut cur) {
        match child.kind() {
            "pair" => {
                let k = child.child_by_field_name("key")?;
                let name = match k.kind() {
                    "property_identifier" => text(unit, k),
                    "string" => string_content(unit, k),
                    _ => return None,
                };
                if name == key {
                    return Some(child.child_by_field_name("value"));
                }
            }
            "shorthand_property_identifier" if text(unit, child) == key => return None,
            "spread_element" => return None,
            _ => {}
        }
    }
    Some(None)
}
