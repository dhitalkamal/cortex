//! the class a python `self` / `cls` receiver belongs to.

use ropey::Rope;
use tree_sitter::Node;

use crate::walk::Up;

/// The class whose method contains `node`. Closures and nested functions are
/// walked through (`def inner(): self.go()` still means the method's self);
/// a function not inside any class, or a use directly in a class body, has no
/// self class.
pub(crate) fn self_class<'t>(node: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
    let mut in_function = false;
    let mut cur = up.up(node);
    while let Some(p) = cur {
        match p.kind() {
            "function_definition" => in_function = true,
            "class_definition" => {
                if !in_function {
                    return None;
                }
                let name = p.child_by_field_name("name")?;
                return Some(rope.byte_slice(name.byte_range()).to_string());
            }
            _ => {}
        }
        cur = up.up(p);
    }
    None
}
