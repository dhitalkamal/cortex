//! ts/js facts route detection needs: which local names are the express,
//! hono or koa-router entry points (by import or require, never by variable
//! name), what a declaration of a router or app looks like, and where a named
//! handler is defined.

use std::collections::HashSet;

use tree_sitter::Node;

use super::js_scope::{imports, string_content, text, Ctx, Import};
use super::js_value::eval;
use super::mounts::join;
use super::url::route_template;
use super::Unit;

// chained `.basePath(..)` calls followed on one declaration
const MAX_PEEL: usize = 8;

/// Local names bound to each framework's entry point in one file.
#[derive(Default)]
pub(crate) struct Names {
    express: HashSet<String>,
    router_fn: HashSet<String>,
    hono: HashSet<String>,
    koa: HashSet<String>,
}

impl Names {
    pub(crate) fn of(binds: &[Import]) -> Self {
        let mut n = Self::default();
        for b in binds {
            let local = b.local.clone();
            match (b.source.as_str(), b.imported.as_deref()) {
                ("express", None) => n.express.insert(local),
                ("express", Some("Router")) => n.router_fn.insert(local),
                ("hono", Some("Hono")) => n.hono.insert(local),
                ("@koa/router" | "koa-router", None | Some("Router")) => n.koa.insert(local),
                _ => false,
            };
        }
        n
    }
}

/// Imports plus `const x = require("..")` bindings of a file's top level.
pub(crate) fn bindings(unit: &Unit) -> Vec<Import> {
    let mut out = imports(unit);
    for d in top_declarators(unit) {
        let (Some(name), Some(value)) = (
            d.child_by_field_name("name"),
            d.child_by_field_name("value"),
        ) else {
            continue;
        };
        let Some(source) = require_source(unit, value) else {
            continue;
        };
        match name.kind() {
            "identifier" => out.push(Import {
                local: text(unit, name).to_string(),
                imported: None,
                source,
            }),
            "object_pattern" => {
                let mut cur = name.walk();
                for p in name.named_children(&mut cur) {
                    let (imported, local) = match p.kind() {
                        "shorthand_property_identifier_pattern" => (p, p),
                        "pair_pattern" => {
                            match (p.child_by_field_name("key"), p.child_by_field_name("value")) {
                                (Some(k), Some(v)) if v.kind() == "identifier" => (k, v),
                                _ => continue,
                            }
                        }
                        _ => continue,
                    };
                    out.push(Import {
                        local: text(unit, local).to_string(),
                        imported: Some(text(unit, imported).to_string()),
                        source: source.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn require_source(unit: &Unit, value: Node) -> Option<String> {
    if value.kind() != "call_expression" {
        return None;
    }
    let func = value.child_by_field_name("function")?;
    if func.kind() != "identifier" || text(unit, func) != "require" {
        return None;
    }
    let arg = value.child_by_field_name("arguments")?.named_child(0)?;
    (arg.kind() == "string").then(|| string_content(unit, arg).to_string())
}

/// Every variable declarator at the top level, exported or not.
pub(crate) fn top_declarators<'a>(unit: &'a Unit) -> Vec<Node<'a>> {
    let root = unit.tree.root_node();
    let mut out = Vec::new();
    let mut cur = root.walk();
    for stmt in root.named_children(&mut cur) {
        let decl = if stmt.kind() == "export_statement" {
            match stmt.child_by_field_name("declaration") {
                Some(d) => d,
                None => continue,
            }
        } else {
            stmt
        };
        if !matches!(decl.kind(), "lexical_declaration" | "variable_declaration") {
            continue;
        }
        let mut c2 = decl.walk();
        out.extend(
            decl.named_children(&mut c2)
                .filter(|d| d.kind() == "variable_declarator"),
        );
    }
    out
}

/// The path a string-like expression evaluates to, normalized; None when it
/// is not known.
pub(crate) fn template_of<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>) -> Option<String> {
    route_template(&eval(ctx, unit, node, 0))
}

/// Framework and base path when `value` creates an app or router.
pub(crate) fn classify<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    names: &Names,
    value: Node<'a>,
) -> Option<(&'static str, String)> {
    let mut bases = Vec::new();
    let mut cur = value;
    for _ in 0..MAX_PEEL {
        let func = match cur.kind() {
            "call_expression" => cur.child_by_field_name("function"),
            _ => None,
        };
        let Some(func) = func.filter(|f| f.kind() == "member_expression") else {
            break;
        };
        let (Some(obj), Some(prop)) = (
            func.child_by_field_name("object"),
            func.child_by_field_name("property"),
        ) else {
            break;
        };
        if text(unit, prop) != "basePath" {
            break;
        }
        let arg = cur
            .child_by_field_name("arguments")
            .and_then(|a| a.named_child(0));
        if let Some(p) = arg.and_then(|a| template_of(ctx, unit, a)) {
            bases.push(p);
        }
        cur = obj;
    }
    let (fw, mut base) = match cur.kind() {
        "new_expression" => {
            let ctor = cur.child_by_field_name("constructor")?;
            if ctor.kind() != "identifier" {
                return None;
            }
            let n = text(unit, ctor);
            if names.hono.contains(n) {
                ("hono", String::new())
            } else if names.koa.contains(n) {
                ("koa-router", koa_prefix(ctx, unit, cur).unwrap_or_default())
            } else {
                return None;
            }
        }
        "call_expression" if bases.is_empty() && is_express_factory(unit, names, cur) => {
            ("express", String::new())
        }
        _ => return None,
    };
    for b in bases.iter().rev() {
        base = join(&base, b);
    }
    Some((fw, base))
}

fn is_express_factory(unit: &Unit, names: &Names, call: Node) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    match func.kind() {
        "identifier" => {
            let n = text(unit, func);
            names.express.contains(n) || names.router_fn.contains(n)
        }
        "member_expression" => {
            let obj = func.child_by_field_name("object");
            let prop = func.child_by_field_name("property");
            matches!((obj, prop), (Some(o), Some(p))
                if o.kind() == "identifier"
                    && names.express.contains(text(unit, o))
                    && text(unit, p) == "Router")
        }
        _ => false,
    }
}

/// `new Router({ prefix: "/api" })`
fn koa_prefix<'a>(ctx: &Ctx<'a>, unit: &'a Unit, new_expr: Node<'a>) -> Option<String> {
    let opts = new_expr.child_by_field_name("arguments")?.named_child(0)?;
    if opts.kind() != "object" {
        return None;
    }
    let mut cur = opts.walk();
    for pair in opts.named_children(&mut cur) {
        let (Some(k), Some(v)) = (
            pair.child_by_field_name("key"),
            pair.child_by_field_name("value"),
        ) else {
            continue;
        };
        if pair.kind() == "pair" && text(unit, k).trim_matches(['"', '\'']) == "prefix" {
            return template_of(ctx, unit, v);
        }
    }
    None
}

/// The name node of a top-level function (declaration, or a const holding a
/// function) called `name`.
pub(crate) fn local_def<'a>(unit: &'a Unit, name: &str) -> Option<Node<'a>> {
    let root = unit.tree.root_node();
    let mut cur = root.walk();
    for stmt in root.named_children(&mut cur) {
        let decl = if stmt.kind() == "export_statement" {
            match stmt.child_by_field_name("declaration") {
                Some(d) => d,
                None => continue,
            }
        } else {
            stmt
        };
        if matches!(
            decl.kind(),
            "function_declaration" | "generator_function_declaration"
        ) {
            if let Some(n) = decl
                .child_by_field_name("name")
                .filter(|n| text(unit, *n) == name)
            {
                return Some(n);
            }
        }
    }
    top_declarators(unit).into_iter().find_map(|d| {
        let n = d.child_by_field_name("name")?;
        let v = d.child_by_field_name("value")?;
        let is_fn = matches!(
            v.kind(),
            "arrow_function" | "function_expression" | "function" | "generator_function"
        );
        (is_fn && n.kind() == "identifier" && text(unit, n) == name).then_some(n)
    })
}

/// 1-based line and column of a node's start.
pub(crate) fn pos(node: Node) -> (usize, usize) {
    let p = node.start_position();
    (p.row + 1, p.column + 1)
}
