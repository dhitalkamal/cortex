//! js/ts default exports: the name a module hands out as its default, read
//! from `export default X`, `export default function X`, `export { X as
//! default }` and the commonjs `module.exports = X`. A default import binds to
//! that name in the module it comes through.

use std::collections::HashSet;

use ropey::Rope;
use tree_sitter::{Node, Tree};

use crate::lang::Lang;

/// The local name a file exports as its default, `None` when it has none or
/// the default is anonymous (an arrow, an object literal, a call).
pub(crate) fn default_export(lang: Lang, tree: &Tree, rope: &Rope) -> Option<String> {
    if !matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        return None;
    }
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let root = tree.root_node();
    let mut found = None;
    for item in root.named_children(&mut root.walk()) {
        match item.kind() {
            "export_statement" => {
                if let Some(name) = export_default_name(item, &text) {
                    found = Some(name);
                }
            }
            // `module.exports = X`: the last one wins, like at runtime
            "expression_statement" => {
                if let Some(name) = module_exports_name(item, &text) {
                    found = Some(name);
                }
            }
            _ => {}
        }
    }
    found
}

fn export_default_name(item: Node, text: &dyn Fn(Node) -> String) -> Option<String> {
    let mut cur = item.walk();
    let is_default = item.children(&mut cur).any(|c| c.kind() == "default");
    if is_default {
        let target = item
            .child_by_field_name("value")
            .or_else(|| item.child_by_field_name("declaration"))?;
        return match target.kind() {
            "identifier" => Some(text(target)),
            "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "abstract_class_declaration" => target.child_by_field_name("name").map(text),
            _ => None,
        };
    }
    // `export { X as default }` without a source
    if item.child_by_field_name("source").is_some() {
        return None;
    }
    let clause = item
        .named_children(&mut item.walk())
        .find(|c| c.kind() == "export_clause")?;
    for spec in clause.named_children(&mut clause.walk()) {
        let alias = spec.child_by_field_name("alias").map(text);
        if alias.as_deref() == Some("default") {
            return spec.child_by_field_name("name").map(text);
        }
    }
    None
}

/// Names a file exports without declaring them under `export`: the local
/// side of `export { a, b as c }` and the identifier of `export default a`.
/// Re-exports with a `from` source name definitions elsewhere, so they are
/// left out.
pub(crate) fn local_export_names(tree: &Tree, rope: &Rope) -> HashSet<String> {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let root = tree.root_node();
    let mut names = HashSet::new();
    for item in root.named_children(&mut root.walk()) {
        if item.kind() != "export_statement" || item.child_by_field_name("source").is_some() {
            continue;
        }
        if let Some(value) = item.child_by_field_name("value") {
            if value.kind() == "identifier" {
                names.insert(text(value));
            }
        }
        for clause in item
            .named_children(&mut item.walk())
            .filter(|c| c.kind() == "export_clause")
        {
            for spec in clause.named_children(&mut clause.walk()) {
                if let Some(name) = spec.child_by_field_name("name") {
                    names.insert(text(name));
                }
            }
        }
    }
    names
}

fn module_exports_name(stmt: Node, text: &dyn Fn(Node) -> String) -> Option<String> {
    let assign = stmt
        .named_child(0)
        .filter(|n| n.kind() == "assignment_expression")?;
    let left = assign.child_by_field_name("left")?;
    if left.kind() != "member_expression" || text(left) != "module.exports" {
        return None;
    }
    let right = assign.child_by_field_name("right")?;
    (right.kind() == "identifier").then(|| text(right))
}
