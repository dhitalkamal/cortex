//! chi structure on top of the go route scan: `Route` and `Group` closures
//! whose `chi.Router` parameter becomes a receiver, and `Mount`.

use tree_sitter::Node;

use super::routes_go::Scan;
use super::routes_go_reg::Kind;
use super::text;

impl<'a> Scan<'a, '_> {
    /// chi `Route`, `Group` and `Mount`: true when the call was one of them.
    pub(super) fn chi_structure(&mut self, node: usize, name: &str, args: &[Node<'a>]) -> bool {
        match name {
            "Route" | "Group" => {
                let (prefix, lit) = if name == "Route" {
                    (args.first().and_then(|a| self.template(*a)), args.get(1))
                } else {
                    (Some(String::new()), args.first())
                };
                if let (Some(prefix), Some(lit)) = (prefix, lit) {
                    self.closure(node, prefix, *lit);
                }
                true
            }
            "Mount" => {
                let child = args.get(1).and_then(|a| {
                    (a.kind() == "identifier")
                        .then(|| self.vars.get(text(self.unit, *a)).copied())
                        .flatten()
                });
                let prefix = args.first().and_then(|a| self.template(*a));
                if let (Some((child, Kind::Chi)), Some(prefix)) = (child, prefix) {
                    self.mounts.mount(node, child, prefix);
                }
                true
            }
            _ => false,
        }
    }

    fn closure(&mut self, parent: usize, prefix: String, lit: Node<'a>) {
        if lit.kind() != "func_literal" {
            return;
        }
        let Some(param) = self.router_param(lit) else {
            return;
        };
        let child = self.mounts.node(String::new());
        self.mounts.mount(parent, child, prefix);
        self.closures.insert(lit.id(), (param, child));
    }

    /// The name of the func literal's parameter typed `chi.Router`.
    fn router_param(&self, lit: Node<'a>) -> Option<String> {
        let params = lit.child_by_field_name("parameters")?;
        let chi = self.imp.chi.as_deref()?;
        let mut cur = params.walk();
        for p in params.named_children(&mut cur) {
            let (Some(ty), Some(name)) =
                (p.child_by_field_name("type"), p.child_by_field_name("name"))
            else {
                continue;
            };
            let is_router = ty.kind() == "qualified_type"
                && ty
                    .child_by_field_name("package")
                    .is_some_and(|k| text(self.unit, k) == chi)
                && ty
                    .child_by_field_name("name")
                    .is_some_and(|n| text(self.unit, n) == "Router");
            if is_router {
                return Some(text(self.unit, name).to_string());
            }
        }
        None
    }
}
