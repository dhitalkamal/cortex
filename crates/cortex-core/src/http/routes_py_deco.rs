//! Flask and fastapi routes written as decorators, and the calls that mount
//! blueprints and routers (`register_blueprint`, `include_router`).

use tree_sitter::Node;

use super::py_scope::kwarg;
use super::py_value::{eval, literal};
use super::routes_py::{Kind, Model};
use super::routes_py_util::{make, positional, template};
use super::url::route_template;
use super::{nodes_of_kind, text, RouteHandler, Unit};

const FLASK_VERBS: [&str; 5] = ["get", "post", "put", "patch", "delete"];
const API_VERBS: [&str; 7] = ["get", "post", "put", "patch", "delete", "head", "options"];

impl<'a> Model<'a> {
    pub(super) fn decorated(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            for dd in nodes_of_kind(unit, "decorated_definition") {
                let Some(name) = dd
                    .child_by_field_name("definition")
                    .filter(|d| d.kind() == "function_definition")
                    .and_then(|d| d.child_by_field_name("name"))
                else {
                    continue;
                };
                let handler = self.handler_at(fi, name);
                let mut cur = dd.walk();
                for dec in dd.children(&mut cur).filter(|c| c.kind() == "decorator") {
                    if let Some(call) = dec.named_child(0).filter(|c| c.kind() == "call") {
                        self.route_decorator(fi, dec, call, &handler);
                    }
                }
            }
        }
    }

    fn route_decorator(
        &mut self,
        fi: usize,
        dec: Node<'a>,
        call: Node<'a>,
        handler: &Option<RouteHandler>,
    ) {
        let units = self.units;
        let Some(unit) = units.get(fi) else { return };
        let Some(callee) = call
            .child_by_field_name("function")
            .filter(|c| c.kind() == "attribute")
        else {
            return;
        };
        let (Some(obj), Some(attr)) = (
            callee.child_by_field_name("object"),
            callee.child_by_field_name("attribute"),
        ) else {
            return;
        };
        let Some((node, kind)) = self.recv_of(fi, obj).map(|r| (r.node, r.kind)) else {
            return;
        };
        let attr = text(unit, attr);
        let (verbs, multi, fw): (&[&str], &str, &str) = match kind {
            Kind::Flask | Kind::Blueprint => (&FLASK_VERBS, "route", "flask"),
            Kind::FastApi | Kind::ApiRouter => (&API_VERBS, "api_route", "fastapi"),
            Kind::Drf => return,
        };
        let methods = if attr == multi {
            self.methods(unit, call)
        } else if verbs.contains(&attr) {
            Some(vec![attr.to_uppercase()])
        } else {
            None
        };
        let Some(methods) = methods else { return };
        let Some(path) = positional(call)
            .first()
            .copied()
            .or_else(|| kwarg(unit, call, "path"))
            .or_else(|| kwarg(unit, call, "rule"))
        else {
            return;
        };
        let Some(tpl) = template(eval(&self.ctx, unit, path, 0)) else {
            return;
        };
        for m in methods {
            let route = make(unit, dec, &m, tpl.clone(), handler.clone(), fw);
            self.mounts.route(node, route);
        }
    }

    /// The upper-cased `methods=[...]` of a route call; GET when absent, None
    /// when it is not a literal collection of literals.
    pub(super) fn methods(&self, unit: &'a Unit, call: Node<'a>) -> Option<Vec<String>> {
        let Some(kw) = kwarg(unit, call, "methods") else {
            return Some(vec!["GET".to_string()]);
        };
        if !matches!(kw.kind(), "list" | "tuple" | "set") {
            return None;
        }
        let mut cur = kw.walk();
        let mut out = Vec::new();
        for item in kw
            .named_children(&mut cur)
            .filter(|n| n.kind() != "comment")
        {
            out.push(literal(&self.ctx, unit, item)?.to_uppercase());
        }
        (!out.is_empty()).then_some(out)
    }

    /// `parent.register_blueprint(child, ...)` and `parent.include_router(...)`.
    pub(super) fn registrations(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            for call in nodes_of_kind(unit, "call") {
                self.registration(fi, unit, call);
            }
        }
    }

    fn registration(&mut self, fi: usize, unit: &'a Unit, call: Node<'a>) {
        let Some(callee) = call
            .child_by_field_name("function")
            .filter(|c| c.kind() == "attribute")
        else {
            return;
        };
        let (Some(obj), Some(attr)) = (
            callee.child_by_field_name("object"),
            callee.child_by_field_name("attribute"),
        ) else {
            return;
        };
        let key = match text(unit, attr) {
            "register_blueprint" => "url_prefix",
            "include_router" => "prefix",
            _ => return,
        };
        let Some(parent) = self
            .recv_of(fi, obj)
            .filter(|r| r.kind != Kind::Drf)
            .map(|r| r.node)
        else {
            return;
        };
        let Some(child_expr) = positional(call).first().copied() else {
            return;
        };
        let Some((child, kind)) = self.recv_of(fi, child_expr).map(|r| (r.node, r.kind)) else {
            return;
        };
        let given =
            kwarg(unit, call, key).and_then(|v| route_template(&eval(&self.ctx, unit, v, 0)));
        let prefix = match kind {
            Kind::Blueprint => {
                self.registered.insert(child);
                let own = self.blueprints.iter().find(|b| b.0 == child);
                given
                    .or_else(|| own.map(|b| b.1.clone()))
                    .unwrap_or_default()
            }
            Kind::ApiRouter => given.unwrap_or_default(),
            _ => return,
        };
        self.mounts.mount(parent, child, prefix);
    }
}
