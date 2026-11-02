//! rust path-qualified references: `crate::a::helper()` records `helper` as a
//! reference qualified by `crate::a`, so resolution can look it up in that
//! module instead of by bare name.

use ropey::Rope;
use tree_sitter::Node;

/// The qualifier of a rust reference that is the last segment of a path:
/// `crate::a` for the `helper` in `crate::a::helper`. `None` for a bare name.
pub(crate) fn qualifier(node: Node, rope: &Rope) -> Option<String> {
    let parent = node.parent().filter(|p| is_path(*p))?;
    if parent.child_by_field_name("name") != Some(node) {
        return None;
    }
    let path = parent.child_by_field_name("path")?;
    Some(rope.byte_slice(path.byte_range()).to_string())
}

/// Whether a captured rust ref should be dropped: a name inside a `use` item
/// (already recorded as an import), or an inner path segment like the `a` in
/// `crate::a::helper`, which names a module rather than a value.
pub(crate) fn skip_ref(node: Node) -> bool {
    let Some(parent) = node.parent().filter(|p| p.kind() == "scoped_identifier") else {
        return false;
    };
    if parent.child_by_field_name("name") != Some(node) {
        return false;
    }
    let inner_segment = parent
        .parent()
        .filter(|g| is_path(*g))
        .and_then(|g| g.child_by_field_name("path"))
        == Some(parent);
    inner_segment || in_use_item(parent)
}

/// Whether a node is the leading `path` segment of a rust path: the `std` in
/// `std::fs::read`, the `Config` in `Config::new`.
pub(crate) fn is_path_head(node: Node) -> bool {
    node.parent()
        .filter(|p| is_path(*p))
        .and_then(|p| p.child_by_field_name("path"))
        == Some(node)
}

// a value path (`a::f`) or a type path (`a::Type`)
fn is_path(node: Node) -> bool {
    matches!(node.kind(), "scoped_identifier" | "scoped_type_identifier")
}

fn in_use_item(node: Node) -> bool {
    let mut current = node.parent();
    while let Some(n) = current {
        if n.kind() == "use_declaration" {
            return true;
        }
        current = n.parent();
    }
    false
}

/// Whether a rust import sits in a `pub` / `pub(crate)` use item, i.e. a
/// re-export other modules reach through.
pub(crate) fn is_reexport(node: Node) -> bool {
    let mut current = node.parent();
    while let Some(n) = current {
        if n.kind() == "use_declaration" {
            let mut cursor = n.walk();
            return n
                .children(&mut cursor)
                .any(|c| c.kind() == "visibility_modifier");
        }
        current = n.parent();
    }
    false
}

/// Whether a rust type name is the name of an associated type rather than a
/// use of a type: the `Item` in `Iterator<Item = u32>` or in `type Out;`.
pub(crate) fn is_assoc_type_name(node: Node) -> bool {
    node.parent().is_some_and(|p| {
        matches!(p.kind(), "type_binding" | "associated_type")
            && p.child_by_field_name("name") == Some(node)
    })
}

/// The module a rust glob import reads from: `super` for `use super::*`,
/// `crate::m` for `use crate::m::*`.
pub(crate) fn glob_path(node: Node, rope: &Rope) -> Option<String> {
    let path = node.named_child(0)?;
    Some(rope.byte_slice(path.byte_range()).to_string())
}

/// Whether a rust identifier captured as a plain use is not one: a macro's
/// own name, a name in a `use` item or an attribute, a path segment (paths
/// have their own captures), a label, or the name an enum variant, module,
/// const, static or macro_rules item declares.
pub(crate) fn skip_use(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let declares = matches!(
        parent.kind(),
        "enum_variant" | "mod_item" | "const_item" | "static_item" | "macro_definition"
    ) && parent.child_by_field_name("name") == Some(node);
    let macro_name =
        parent.kind() == "macro_invocation" && parent.child_by_field_name("macro") == Some(node);
    declares
        || macro_name
        || is_path(parent)
        || matches!(parent.kind(), "label" | "extern_crate_declaration")
        || in_use_item(node)
        || has_ancestor(node, &["attribute_item", "inner_attribute_item"])
}

fn has_ancestor(node: Node, kinds: &[&str]) -> bool {
    let mut current = node.parent();
    while let Some(n) = current {
        if kinds.contains(&n.kind()) {
            return true;
        }
        current = n.parent();
    }
    false
}
