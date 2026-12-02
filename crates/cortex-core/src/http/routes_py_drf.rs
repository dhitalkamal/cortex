//! DRF routers: `router.register(prefix, ViewSet)` gives the list and detail
//! routes, and `@action` methods on the viewset add their own.

use tree_sitter::Node;

use super::mounts::join;
use super::py_scope::kwarg;
use super::py_value::{eval, literal};
use super::routes_py::{Def, Kind, Model};
use super::routes_py_util::{make, positional, template};
use super::url::{route_template, Part};
use super::{nodes_of_kind, text, RouteHandler, Unit};

const LIST: [&str; 2] = ["GET", "POST"];
const DETAIL: [&str; 4] = ["GET", "PUT", "PATCH", "DELETE"];

impl<'a> Model<'a> {
    pub(super) fn drf(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            for call in nodes_of_kind(unit, "call") {
                self.register(fi, call);
            }
        }
    }

    fn register(&mut self, fi: usize, call: Node<'a>) {
        let units = self.units;
        let Some(unit) = units.get(fi) else { return };
        let Some(callee) = call
            .child_by_field_name("function")
            .filter(|c| c.kind() == "attribute")
        else {
            return;
        };
        let is_register = callee
            .child_by_field_name("attribute")
            .is_some_and(|a| text(unit, a) == "register");
        let Some(node) = callee
            .child_by_field_name("object")
            .and_then(|o| self.recv_of(fi, o))
            .filter(|r| r.kind == Kind::Drf && is_register)
            .map(|r| r.node)
        else {
            return;
        };
        let pos = positional(call);
        let Some(prefix) = pos.first().copied().or_else(|| kwarg(unit, call, "prefix")) else {
            return;
        };
        let Some(set) = pos.get(1).copied().or_else(|| kwarg(unit, call, "viewset")) else {
            return;
        };
        let Some(list) = template(eval(&self.ctx, unit, prefix, 0)) else {
            return;
        };
        let detail = join(&list, "{}");
        let def = self.def_of(fi, set);
        let handler = def.as_ref().and_then(|d| self.handler_at(d.file, d.name));
        let mut routes = Vec::new();
        for (path, methods) in [(&list, &LIST[..]), (&detail, &DETAIL[..])] {
            for m in methods {
                routes.push(make(unit, call, m, path.clone(), handler.clone(), "drf"));
            }
        }
        if let Some(d) = &def {
            for (method, path, h) in self.actions(d, &list, &detail) {
                routes.push(make(unit, call, &method, path, Some(h), "drf"));
            }
        }
        for r in routes {
            self.mounts.route(node, r);
        }
    }

    /// (method, path, handler) of every `@action` method in a viewset class.
    fn actions(
        &self,
        class: &Def<'a>,
        list: &str,
        detail: &str,
    ) -> Vec<(String, String, RouteHandler)> {
        let units = self.units;
        let mut out = Vec::new();
        let Some(unit) = units.get(class.file) else {
            return out;
        };
        let Some(body) = class.node.child_by_field_name("body") else {
            return out;
        };
        let mut cur = body.walk();
        for stmt in body.named_children(&mut cur) {
            let Some(name) = stmt
                .child_by_field_name("definition")
                .filter(|d| d.kind() == "function_definition")
                .and_then(|d| d.child_by_field_name("name"))
            else {
                continue;
            };
            let Some(handler) = self.handler_at(class.file, name) else {
                continue;
            };
            let mut dc = stmt.walk();
            for dec in stmt.children(&mut dc).filter(|c| c.kind() == "decorator") {
                let Some(call) = dec.named_child(0).filter(|c| c.kind() == "call") else {
                    continue;
                };
                if !is_action(unit, call) {
                    continue;
                }
                let is_detail = match kwarg(unit, call, "detail").map(|v| v.kind()) {
                    Some("true") => true,
                    Some("false") => false,
                    _ => continue,
                };
                let seg = kwarg(unit, call, "url_path")
                    .and_then(|v| literal(&self.ctx, unit, v))
                    .unwrap_or_else(|| handler.name.clone());
                let seg = route_template(&[Part::Lit(seg)]).unwrap_or_default();
                let path = join(if is_detail { detail } else { list }, &seg);
                for m in self.methods(unit, call).unwrap_or_default() {
                    out.push((m, path.clone(), handler.clone()));
                }
            }
        }
        out
    }
}

fn is_action(unit: &Unit, call: Node) -> bool {
    let Some(f) = call.child_by_field_name("function") else {
        return false;
    };
    match f.kind() {
        "identifier" => text(unit, f) == "action",
        "attribute" => f
            .child_by_field_name("attribute")
            .is_some_and(|a| text(unit, a) == "action"),
        _ => false,
    }
}
