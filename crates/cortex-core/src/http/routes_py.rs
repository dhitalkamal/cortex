//! Routes registered in python files: flask and fastapi decorators, django
//! `urlpatterns` and DRF routers. Receivers (apps, blueprints, routers) are
//! the variables assigned from a framework import, never a bare name; mounts
//! are composed across files by `mounts`. Anything with an odd shape is
//! skipped.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::mounts::Mounts;
use super::py_scope::{from_imports, kwarg, Ctx, FromImport};
use super::py_value::eval;
use super::routes_py_util::{enclosing_fns, import_names, kind_of};
use super::url::route_template;
use super::{nodes_of_kind, text, HttpRoute, RouteHandler, Unit};

/// Every python route in `units`, mounts applied. The units should arrive in
/// a stable order (by path) for a stable result.
pub fn detect_routes_py(units: &[Unit]) -> Vec<HttpRoute> {
    let mut model = Model::new(units);
    model.declare();
    model.decorated();
    model.registrations();
    model.django();
    model.drf();
    model.finish()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Flask,
    Blueprint,
    FastApi,
    ApiRouter,
    Drf,
}

pub(super) struct Recv {
    pub node: usize,
    pub kind: Kind,
}

/// A top-level def or class found by name.
pub(super) struct Def<'a> {
    pub file: usize,
    pub node: Node<'a>,
    pub name: Node<'a>,
}

pub(super) struct Model<'a> {
    pub units: &'a [Unit],
    pub ctx: Ctx<'a>,
    index: HashMap<&'a str, usize>,
    froms: Vec<Vec<FromImport>>,
    mods: Vec<HashMap<String, String>>,
    /// receivers by (file, enclosing function node id or None for module
    /// level, variable name)
    recvs: HashMap<(usize, Option<usize>, String), Recv>,
    /// blueprint nodes with their own prefix, in declaration order
    pub blueprints: Vec<(usize, String)>,
    pub registered: HashSet<usize>,
    /// the mounts node of each django urls file
    pub files: HashMap<usize, usize>,
    pub mounts: Mounts,
}

impl<'a> Model<'a> {
    fn new(units: &'a [Unit]) -> Self {
        Self {
            units,
            ctx: Ctx::new(units),
            index: units
                .iter()
                .enumerate()
                .map(|(i, u)| (u.path.as_str(), i))
                .collect(),
            froms: units.iter().map(from_imports).collect(),
            mods: units.iter().map(import_names).collect(),
            recvs: HashMap::new(),
            blueprints: Vec::new(),
            registered: HashSet::new(),
            files: HashMap::new(),
            mounts: Mounts::default(),
        }
    }

    pub(super) fn froms(&self, fi: usize) -> &[FromImport] {
        self.froms.get(fi).map_or(&[], Vec::as_slice)
    }

    /// The loaded file a dotted module name points at, seen from `unit`.
    pub(super) fn module_file(&self, unit: &Unit, module: &str) -> Option<usize> {
        let file = self.ctx.resolve(unit, 0, module)?;
        self.index.get(file.path.as_str()).copied()
    }

    fn declare(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            for assign in nodes_of_kind(unit, "assignment") {
                let (Some(left), Some(right)) = (
                    assign.child_by_field_name("left"),
                    assign.child_by_field_name("right"),
                ) else {
                    continue;
                };
                if left.kind() != "identifier" || right.kind() != "call" {
                    continue;
                }
                let Some(kind) = right
                    .child_by_field_name("function")
                    .and_then(|c| self.ctor(fi, c))
                else {
                    continue;
                };
                let name = text(unit, left).to_string();
                let scope = enclosing_fns(assign).first().copied();
                if self.recvs.contains_key(&(fi, scope, name.clone())) {
                    continue;
                }
                let key = match kind {
                    Kind::Blueprint => "url_prefix",
                    _ => "prefix",
                };
                let own = kwarg(unit, right, key)
                    .and_then(|v| route_template(&eval(&self.ctx, unit, v, 0)))
                    .unwrap_or_default();
                let base = if kind == Kind::ApiRouter {
                    own.clone()
                } else {
                    String::new()
                };
                let node = self.mounts.node(base);
                if kind == Kind::Blueprint {
                    self.blueprints.push((node, own));
                }
                self.recvs.insert((fi, scope, name), Recv { node, kind });
            }
        }
    }

    /// The framework a constructor call's callee comes from, by import.
    fn ctor(&self, fi: usize, callee: Node<'a>) -> Option<Kind> {
        let unit = self.units.get(fi)?;
        let froms = self.froms.get(fi)?;
        match callee.kind() {
            "identifier" => {
                let name = text(unit, callee);
                let imp = froms.iter().find(|i| i.local == name && i.dots == 0)?;
                kind_of(&imp.module, &imp.imported)
            }
            "attribute" => {
                let obj = callee.child_by_field_name("object")?;
                let attr = text(unit, callee.child_by_field_name("attribute")?);
                let name = text(unit, obj);
                if let Some(m) = self.mods.get(fi)?.get(name) {
                    return kind_of(m, attr);
                }
                let imp = froms.iter().find(|i| i.local == name && i.dots == 0)?;
                kind_of(&format!("{}.{}", imp.module, imp.imported), attr)
            }
            _ => None,
        }
    }

    /// The file and name an expression points at: a name here or imported
    /// by name, or `module.name` for a module imported by `from p import m`.
    fn target(&self, fi: usize, expr: Node<'a>) -> Option<(usize, String)> {
        let unit = self.units.get(fi)?;
        let froms = self.froms.get(fi)?;
        match expr.kind() {
            "identifier" => {
                let name = text(unit, expr);
                let Some(imp) = froms.iter().find(|i| i.local == name) else {
                    return Some((fi, name.to_string()));
                };
                let file = self.ctx.resolve(unit, imp.dots, &imp.module)?;
                Some((*self.index.get(file.path.as_str())?, imp.imported.clone()))
            }
            "attribute" => {
                let obj = expr.child_by_field_name("object")?;
                if obj.kind() != "identifier" {
                    return None;
                }
                let attr = text(unit, expr.child_by_field_name("attribute")?);
                let name = text(unit, obj);
                let imp = froms.iter().find(|i| i.local == name)?;
                let module = if imp.module.is_empty() {
                    imp.imported.clone()
                } else {
                    format!("{}.{}", imp.module, imp.imported)
                };
                let file = self.ctx.resolve(unit, imp.dots, &module)?;
                Some((*self.index.get(file.path.as_str())?, attr.to_string()))
            }
            _ => None,
        }
    }

    pub(super) fn recv_of(&self, fi: usize, expr: Node<'a>) -> Option<&Recv> {
        let (file, name) = self.target(fi, expr)?;
        if file == fi && expr.kind() == "identifier" {
            // a variable declared in an enclosing function shadows the module one
            for scope in enclosing_fns(expr) {
                if let Some(r) = self.recvs.get(&(file, Some(scope), name.clone())) {
                    return Some(r);
                }
            }
        }
        self.recvs.get(&(file, None, name))
    }

    pub(super) fn def_of(&self, fi: usize, expr: Node<'a>) -> Option<Def<'a>> {
        let (file, want) = self.target(fi, expr)?;
        let units: &'a [Unit] = self.units;
        let unit = units.get(file)?;
        let root = unit.tree.root_node();
        let mut cur = root.walk();
        for stmt in root.named_children(&mut cur) {
            let node = match stmt.kind() {
                "decorated_definition" => stmt.child_by_field_name("definition"),
                _ => Some(stmt),
            };
            let Some(node) =
                node.filter(|n| matches!(n.kind(), "function_definition" | "class_definition"))
            else {
                continue;
            };
            if let Some(name) = node
                .child_by_field_name("name")
                .filter(|n| text(unit, *n) == want)
            {
                return Some(Def { file, node, name });
            }
        }
        None
    }

    pub(super) fn handler_at(&self, file: usize, name: Node<'a>) -> Option<RouteHandler> {
        let unit = self.units.get(file)?;
        let at = name.start_position();
        Some(RouteHandler {
            name: text(unit, name).to_string(),
            path: unit.path.clone(),
            line: at.row + 1,
            column: at.column + 1,
        })
    }

    pub(super) fn handler_of(&self, fi: usize, expr: Node<'a>) -> Option<RouteHandler> {
        let d = self.def_of(fi, expr)?;
        self.handler_at(d.file, d.name)
    }

    /// The mounts node of a django urls file, created on first use.
    pub(super) fn file_node(&mut self, fi: usize) -> usize {
        if let Some(n) = self.files.get(&fi) {
            return *n;
        }
        let n = self.mounts.node(String::new());
        self.files.insert(fi, n);
        n
    }

    /// Flask blueprints nobody registered keep their own prefix, so they hang
    /// off one bare root.
    fn finish(mut self) -> Vec<HttpRoute> {
        let top = self.mounts.node(String::new());
        for (node, own) in &self.blueprints {
            if !self.registered.contains(node) {
                self.mounts.mount(top, *node, own.clone());
            }
        }
        self.mounts.expand()
    }
}
