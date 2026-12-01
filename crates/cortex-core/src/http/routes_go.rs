//! Routes registered in go files: net/http mux patterns, gin engines and
//! groups, chi routers, `Route` closures and `Mount`. A framework is
//! recognized by its import path, and a receiver by the constructor it was
//! assigned from (or, for a chi closure, its `chi.Router` parameter), never
//! by its name. Groups and mounts compose through `mounts`; anything with an
//! odd shape is skipped.

use std::collections::HashMap;

use tree_sitter::Node;

use super::go_scope::Ctx;
use super::go_value::{eval, literal};
use super::mounts::Mounts;
use super::routes_go_imports::Imports;
use super::routes_go_reg::{bare_wildcards, handler, spec, split_pattern, Kind, Method};
use super::url::route_template;
use super::{nodes_of_kind, text, HttpRoute, Unit};

/// Every go route in `units`, mounts applied. The units should arrive in a
/// stable order (by path) for a stable result.
pub fn detect_routes_go(units: &[Unit]) -> Vec<HttpRoute> {
    let ctx = Ctx::new(units);
    let mut mounts = Mounts::default();
    for unit in units {
        let imp = Imports::of(unit);
        if imp.http.is_none() && imp.gin.is_none() && imp.chi.is_none() {
            continue;
        }
        let mut scan = Scan {
            ctx: &ctx,
            unit,
            imp,
            mounts: &mut mounts,
            vars: HashMap::new(),
            closures: HashMap::new(),
            default_mux: None,
        };
        scan.run();
    }
    mounts.expand()
}

pub(super) struct Scan<'a, 'm> {
    pub(super) ctx: &'a Ctx<'a>,
    pub(super) unit: &'a Unit,
    pub(super) imp: Imports,
    pub(super) mounts: &'m mut Mounts,
    /// receivers by variable name; the last binding in source order wins
    pub(super) vars: HashMap<String, (usize, Kind)>,
    /// chi closures by func literal id: the router parameter's name and node
    pub(super) closures: HashMap<usize, (String, usize)>,
    default_mux: Option<usize>,
}

impl<'a> Scan<'a, '_> {
    fn run(&mut self) {
        let mut nodes = nodes_of_kind(self.unit, "short_var_declaration");
        nodes.extend(nodes_of_kind(self.unit, "call_expression"));
        // declarations and calls interleave in source order, so a variable is
        // known to the calls after it and not before
        nodes.sort_by_key(|n| n.start_byte());
        for n in nodes {
            if n.kind() == "short_var_declaration" {
                self.declare(n);
            } else {
                self.call(n);
            }
        }
    }

    /// `pkg.func(...)` as (package name, function name).
    fn qualified(&self, call: Node<'a>) -> Option<(&'a str, &'a str)> {
        let f = call.child_by_field_name("function")?;
        if f.kind() != "selector_expression" {
            return None;
        }
        let owner = f.child_by_field_name("operand")?;
        let name = f.child_by_field_name("field")?;
        (owner.kind() == "identifier").then(|| (text(self.unit, owner), text(self.unit, name)))
    }

    fn constructed(&self, value: Node<'a>) -> Option<Kind> {
        if value.kind() != "call_expression" {
            return None;
        }
        let (owner, func) = self.qualified(value)?;
        let is =
            |k: Kind, names: &[&str]| self.imp.of_kind(k) == Some(owner) && names.contains(&func);
        if is(Kind::Std, &["NewServeMux"]) {
            Some(Kind::Std)
        } else if is(Kind::Gin, &["Default", "New"]) {
            Some(Kind::Gin)
        } else if is(Kind::Chi, &["NewRouter", "NewMux"]) {
            Some(Kind::Chi)
        } else {
            None
        }
    }

    fn declare(&mut self, decl: Node<'a>) {
        let (Some(left), Some(right)) = (
            decl.child_by_field_name("left"),
            decl.child_by_field_name("right"),
        ) else {
            return;
        };
        if left.named_child_count() != right.named_child_count() {
            return;
        }
        for i in 0..left.named_child_count() {
            let (Some(name), Some(value)) = (left.named_child(i), right.named_child(i)) else {
                continue;
            };
            if name.kind() != "identifier" {
                continue;
            }
            let bound = match self.constructed(value) {
                Some(kind) => Some((self.mounts.node(String::new()), kind)),
                None => self.gin_group(value),
            };
            let key = text(self.unit, name).to_string();
            match bound {
                Some(b) => self.vars.insert(key, b),
                // a rebinding to something else hides the old receiver
                None => self.vars.remove(&key),
            };
        }
    }

    /// `parent.Group("/p")` on a gin receiver: a child node under the prefix.
    fn gin_group(&mut self, value: Node<'a>) -> Option<(usize, Kind)> {
        let f = value.child_by_field_name("function")?;
        if value.kind() != "call_expression" || f.kind() != "selector_expression" {
            return None;
        }
        if text(self.unit, f.child_by_field_name("field")?) != "Group" {
            return None;
        }
        let (parent, kind) = self.receiver(f.child_by_field_name("operand")?, value)?;
        if kind != Kind::Gin {
            return None;
        }
        let args = args_of(value);
        let prefix = self.template(*args.first()?)?;
        let child = self.mounts.node(String::new());
        self.mounts.mount(parent, child, prefix);
        Some((child, Kind::Gin))
    }

    pub(super) fn template(&self, arg: Node<'a>) -> Option<String> {
        route_template(&bare_wildcards(eval(self.ctx, self.unit, arg, 0)))
    }

    /// The node and kind a receiver expression stands for, seen from `at`.
    fn receiver(&self, expr: Node<'a>, at: Node<'a>) -> Option<(usize, Kind)> {
        match expr.kind() {
            "identifier" => {
                let name = text(self.unit, expr);
                let mut cur = at.parent();
                while let Some(n) = cur {
                    if let Some((param, node)) = self.closures.get(&n.id()) {
                        if param == name {
                            return Some((*node, Kind::Chi));
                        }
                    }
                    cur = n.parent();
                }
                self.vars.get(name).copied()
            }
            // `r.With(mw)` returns the same router with middleware
            "call_expression" => {
                let f = expr.child_by_field_name("function")?;
                let is_with = f.kind() == "selector_expression"
                    && f.child_by_field_name("field")
                        .is_some_and(|n| text(self.unit, n) == "With");
                self.receiver(f.child_by_field_name("operand")?.to_owned(), at)
                    .filter(|_| is_with)
            }
            _ => None,
        }
    }

    fn call(&mut self, call: Node<'a>) {
        let Some(callee) = call.child_by_field_name("function") else {
            return;
        };
        if callee.kind() != "selector_expression" {
            return;
        }
        let (Some(operand), Some(field)) = (
            callee.child_by_field_name("operand"),
            callee.child_by_field_name("field"),
        ) else {
            return;
        };
        let name = text(self.unit, field);
        let is_pkg = operand.kind() == "identifier"
            && self.imp.http.as_deref() == Some(text(self.unit, operand));
        let (node, kind) = if is_pkg {
            if !matches!(name, "HandleFunc" | "Handle") {
                return;
            }
            (self.default_mux(), Kind::Std)
        } else {
            match self.receiver(operand, call) {
                Some(r) => r,
                None => return,
            }
        };
        let args = args_of(call);
        if kind == Kind::Chi && self.chi_structure(node, name, &args) {
            return;
        }
        if let Some((method, at)) = spec(kind, name) {
            self.register(call, node, kind, (method, at), &args);
        }
    }

    fn default_mux(&mut self) -> usize {
        match self.default_mux {
            Some(n) => n,
            None => {
                let n = self.mounts.node(String::new());
                self.default_mux = Some(n);
                n
            }
        }
    }

    fn register(
        &mut self,
        call: Node<'a>,
        node: usize,
        kind: Kind,
        (method, path_at): (Method, usize),
        args: &[Node<'a>],
    ) {
        if args.len() < path_at + 2 {
            return;
        }
        let path_arg = args[path_at];
        let (method, template) = match method {
            Method::Fixed(m) => (m, self.template(path_arg)),
            Method::Arg0 => {
                let m = literal(self.ctx, self.unit, args[0]).map(|m| m.to_uppercase());
                let Some(m) = m else { return };
                (m, self.template(path_arg))
            }
            Method::Pattern => {
                let Some(pattern) = literal(self.ctx, self.unit, path_arg) else {
                    return;
                };
                match split_pattern(&pattern) {
                    Some((m, t)) => (m, Some(t)),
                    None => return,
                }
            }
        };
        let Some(template) = template else { return };
        let last = args[args.len() - 1];
        let http = self.imp.http.as_deref();
        let at = call.start_position();
        self.mounts.route(
            node,
            HttpRoute {
                method,
                path_template: template,
                handler: handler(self.ctx, self.unit, http, last),
                path: self.unit.path.clone(),
                line: at.row + 1,
                column: at.column + 1,
                framework: kind.framework().to_string(),
            },
        );
    }
}

fn args_of(call: Node) -> Vec<Node> {
    let Some(list) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    let mut cur = list.walk();
    list.named_children(&mut cur)
        .filter(|n| n.kind() != "comment")
        .collect()
}
