//! Routes registered on express apps and routers, hono apps and koa routers
//! in ts/js files. Receivers are the variables declared from a framework
//! import (see `routes_js_model`); mounts are composed across files by
//! `mounts`. Anything with an odd shape is skipped.

use std::collections::HashMap;

use tree_sitter::Node;

use super::js_scope::{resolve_source, text, Ctx, Import};
use super::mounts::Mounts;
use super::routes_js_chain::is_chain_top;
use super::routes_js_model::{
    bindings, classify, local_def, pos, template_of, top_declarators, Names,
};
use super::{nodes_of_kind, HttpRoute, RouteHandler, Unit};

/// Every express, hono and koa-router route in `units`, mounts applied. The
/// units should arrive in a stable order (by path) for a stable result.
pub fn detect_routes_js(units: &[Unit]) -> Vec<HttpRoute> {
    let mut model = Model::new(units);
    model.declare();
    model.exports();
    for (fi, unit) in units.iter().enumerate() {
        for call in nodes_of_kind(unit, "call_expression") {
            if is_chain_top(call) {
                model.chain(fi, call);
            }
        }
    }
    model.mounts.expand()
}

pub(super) struct Model<'a> {
    pub(super) units: &'a [Unit],
    pub(super) ctx: Ctx<'a>,
    pub(super) index: HashMap<&'a str, usize>,
    pub(super) binds: Vec<Vec<Import>>,
    pub(super) names: Vec<Names>,
    /// router or app variables by (file, name) -> mounts node
    pub(super) decl: HashMap<(usize, String), usize>,
    /// framework of each mounts node
    pub(super) fw: Vec<&'static str>,
    pub(super) default_export: HashMap<usize, usize>,
    pub(super) mounts: Mounts,
}

impl<'a> Model<'a> {
    fn new(units: &'a [Unit]) -> Self {
        let binds: Vec<Vec<Import>> = units.iter().map(bindings).collect();
        Self {
            units,
            ctx: Ctx::new(units),
            index: units
                .iter()
                .enumerate()
                .map(|(i, u)| (u.path.as_str(), i))
                .collect(),
            names: binds.iter().map(|b| Names::of(b)).collect(),
            binds,
            decl: HashMap::new(),
            fw: Vec::new(),
            default_export: HashMap::new(),
            mounts: Mounts::default(),
        }
    }

    fn declare(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            for d in top_declarators(unit) {
                let (Some(name), Some(value)) = (
                    d.child_by_field_name("name"),
                    d.child_by_field_name("value"),
                ) else {
                    continue;
                };
                if name.kind() != "identifier" {
                    continue;
                }
                let Some((fw, base)) = classify(&self.ctx, unit, &self.names[fi], value) else {
                    continue;
                };
                let id = self.mounts.node(base);
                self.fw.push(fw);
                self.decl.insert((fi, text(unit, name).to_string()), id);
            }
        }
    }

    /// `export default router` and `module.exports = router`.
    fn exports(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            let root = unit.tree.root_node();
            let mut cur = root.walk();
            for stmt in root.named_children(&mut cur) {
                let name = match stmt.kind() {
                    "export_statement" => {
                        let is_default = (0..stmt.child_count())
                            .any(|i| stmt.child(i).is_some_and(|c| c.kind() == "default"));
                        stmt.child_by_field_name("value").filter(|_| is_default)
                    }
                    "expression_statement" => stmt
                        .named_child(0)
                        .filter(|a| a.kind() == "assignment_expression")
                        .filter(|a| {
                            a.child_by_field_name("left")
                                .is_some_and(|l| text(unit, l) == "module.exports")
                        })
                        .and_then(|a| a.child_by_field_name("right")),
                    _ => None,
                };
                let found = name
                    .filter(|n| n.kind() == "identifier")
                    .and_then(|n| self.decl.get(&(fi, text(unit, n).to_string())));
                if let Some(id) = found {
                    self.default_export.insert(fi, *id);
                }
            }
        }
    }

    pub(super) fn target(&self, fi: usize, source: &str) -> Option<usize> {
        let found = resolve_source(&self.ctx, &self.units[fi], source)?;
        self.index.get(found.path.as_str()).copied()
    }

    /// The mounts node a name stands for: declared here, or imported.
    pub(super) fn resolve_ref(&self, fi: usize, name: &str) -> Option<usize> {
        if let Some(id) = self.decl.get(&(fi, name.to_string())) {
            return Some(*id);
        }
        let imp = self.binds[fi].iter().find(|i| i.local == name)?;
        let t = self.target(fi, &imp.source)?;
        match &imp.imported {
            None => self.default_export.get(&t).copied(),
            Some(n) => self.decl.get(&(t, n.clone())).copied(),
        }
    }

    /// A node expression (`router` or koa's `router.routes()`) as a node.
    pub(super) fn node_ref(&self, fi: usize, expr: Node<'a>) -> Option<usize> {
        let unit = &self.units[fi];
        let ident = match expr.kind() {
            "identifier" => expr,
            "call_expression" => {
                let func = expr.child_by_field_name("function")?;
                let prop = func.child_by_field_name("property")?;
                let obj = func.child_by_field_name("object")?;
                if func.kind() != "member_expression"
                    || !matches!(text(unit, prop), "routes" | "middleware")
                    || obj.kind() != "identifier"
                {
                    return None;
                }
                obj
            }
            _ => return None,
        };
        self.resolve_ref(fi, text(unit, ident))
    }

    /// The paths a path argument stands for (an array gives several).
    pub(super) fn paths_of(&self, fi: usize, node: Node<'a>) -> Vec<String> {
        let unit = &self.units[fi];
        if node.kind() == "array" {
            let mut cur = node.walk();
            return node
                .named_children(&mut cur)
                .filter_map(|e| template_of(&self.ctx, unit, e))
                .collect();
        }
        template_of(&self.ctx, unit, node).into_iter().collect()
    }

    pub(super) fn handler(&self, fi: usize, arg: Node<'a>) -> Option<RouteHandler> {
        if arg.kind() != "identifier" {
            return None;
        }
        let name = text(&self.units[fi], arg);
        let (ti, def_name) = match local_def(&self.units[fi], name) {
            Some(_) => (fi, name.to_string()),
            None => {
                let imp = self.binds[fi].iter().find(|i| i.local == name)?;
                (self.target(fi, &imp.source)?, imp.imported.clone()?)
            }
        };
        let unit = &self.units[ti];
        let node = local_def(unit, &def_name)?;
        let (line, column) = pos(node);
        Some(RouteHandler {
            name: def_name,
            path: unit.path.clone(),
            line,
            column,
        })
    }
}
