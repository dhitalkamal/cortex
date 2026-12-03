//! rust path-qualified references: `crate::a::helper()` records `helper` as a
//! reference qualified by `crate::a`, so resolution can look it up in that
//! module instead of by bare name.

use ropey::Rope;
use tree_sitter::Node;

/// The qualifier of a rust reference that is the last segment of a path:
/// `crate::a` for the `helper` in `crate::a::helper`. `None` for a bare name.
pub(crate) fn qualifier(node: Node, rope: &Rope) -> Option<String> {
    let local = local_qualifier(node, rope);
    if !in_use_item(node) {
        return local;
    }
    // inside a use tree the enclosing groups are part of the path:
    // `use a::{b::c}` qualifies `b` by `a`, and `c` by `a::b`
    match (group_prefix(node, rope), local) {
        (Some(group), Some(l)) => Some(format!("{group}::{l}")),
        (Some(group), None) => Some(group),
        (None, l) => l,
    }
}

/// The paths of the use groups around a node, outermost first, joined: the
/// `a` of `use a::{b::c}`. A group whose own path holds the node is not a
/// prefix of it (`routing` in `use x::routing::{..}` is qualified by `x`).
pub(crate) fn group_prefix(node: Node, rope: &Rope) -> Option<String> {
    let mut parts = Vec::new();
    let mut cur = node;
    while let Some(p) = cur.parent() {
        if p.kind() == "use_declaration" {
            break;
        }
        if p.kind() == "scoped_use_list" {
            if let Some(path) = p.child_by_field_name("path") {
                let holds =
                    path.start_byte() <= node.start_byte() && node.end_byte() <= path.end_byte();
                if !holds {
                    parts.push(rope.byte_slice(path.byte_range()).to_string());
                }
            }
        }
        cur = p;
    }
    parts.reverse();
    (!parts.is_empty()).then(|| parts.join("::"))
}

/// The head of a use group's path: `routing` in `use x::{routing::{a, b}}`.
pub(crate) fn is_group_head(node: Node) -> bool {
    node.parent().is_some_and(|p| {
        p.kind() == "scoped_use_list" && p.child_by_field_name("path") == Some(node)
    })
}

/// The qualifier written in the path itself: the `a::b` of `a::b::c`.
fn local_qualifier(node: Node, rope: &Rope) -> Option<String> {
    let parent = node.parent().filter(|p| is_path(*p))?;
    if parent.child_by_field_name("name") != Some(node) {
        return None;
    }
    let path = parent.child_by_field_name("path")?;
    let text = rope.byte_slice(path.byte_range()).to_string();
    // `Self::f` in an impl (or a trait) is the type's own `f`
    if text == "Self" {
        if let Some(ty) = crate::symbol_meta::container_of(node, rope, &crate::walk::Plain) {
            return Some(ty);
        }
    }
    Some(text)
}

/// Whether a captured rust ref should be dropped: the last name of a `use`
/// path, which the import already records. Inner segments are kept (see
/// `is_inner_segment`): the `a` in `crate::a::helper` is a use of module `a`.
pub(crate) fn skip_ref(node: Node) -> bool {
    let Some(parent) = node.parent().filter(|p| p.kind() == "scoped_identifier") else {
        return false;
    };
    if parent.child_by_field_name("name") != Some(node) {
        return false;
    }
    in_use_item(parent) && !is_inner_segment(node)
}

/// A name in the middle of a path: the `a` in `crate::a::helper` or
/// `use x::a::f`. It names a module or type the path passes through, so it is
/// a quiet use: resolved when it can be, never reported when it cannot
/// (`std::fs::read`).
pub(crate) fn is_inner_segment(node: Node) -> bool {
    let Some(parent) = node.parent().filter(|p| is_path(*p)) else {
        return false;
    };
    // the path of a longer path, or of a use group (`use x::routing::{..}`)
    parent.child_by_field_name("name") == Some(node)
        && parent
            .parent()
            .filter(|g| is_path(*g) || g.kind() == "scoped_use_list")
            .and_then(|g| g.child_by_field_name("path"))
            == Some(parent)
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
    // between a name and its `use` item there are only use-tree nodes, so
    // the walk stops at the first other ancestor: O(path), not O(tree depth),
    // which matters because every captured identifier asks
    let mut current = node.parent();
    while let Some(n) = current {
        match n.kind() {
            "use_declaration" => return true,
            "scoped_identifier" | "scoped_use_list" | "use_list" | "use_as_clause"
            | "use_wildcard" => {}
            _ => return false,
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

/// Whether a rust identifier captured as a plain use is not one: a name in a
/// `use` item, a path segment (paths have their own captures), a label, or the
/// name an enum variant, module, const, static or macro_rules item declares.
/// A macro's own name (`json!`) and names in attributes (`#[derive(Serialize)]`)
/// are uses of whatever they name.
pub(crate) fn skip_use(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let declares = matches!(
        parent.kind(),
        "enum_variant" | "mod_item" | "const_item" | "static_item" | "macro_definition"
    ) && parent.child_by_field_name("name") == Some(node);
    // a macro's name is captured by its own pattern (`ref.mname`)
    let macro_name =
        parent.kind() == "macro_invocation" && parent.child_by_field_name("macro") == Some(node);
    declares
        || macro_name
        || crate::macro_members::is_member_name(node)
        || is_path(parent)
        || matches!(parent.kind(), "label" | "extern_crate_declaration")
        || in_use_item(node)
}

/// The `#[path = "x.rs"]` value on the `mod` item whose name is `node`, read
/// from the attribute items just before it. `None` when there is no path.
pub(crate) fn mod_path_attr(node: Node, rope: &Rope) -> Option<String> {
    let item = node.parent().filter(|p| p.kind() == "mod_item")?;
    let mut prev = item.prev_named_sibling();
    while let Some(attr) = prev.filter(|a| a.kind() == "attribute_item") {
        let text = rope.byte_slice(attr.byte_range()).to_string();
        let inner = text.trim_start_matches("#[").trim_end_matches(']').trim();
        if let Some(rest) = inner.strip_prefix("path") {
            let value = rest.trim_start().strip_prefix('=')?.trim();
            return Some(value.trim_matches('"').to_string());
        }
        prev = attr.prev_named_sibling();
    }
    None
}

/// Whether a node sits inside a `macro_rules!` body, whose tokens are a
/// template, not items.
pub(crate) fn in_macro_definition(node: Node) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.kind() == "macro_definition" {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// The reference kind of a rust name by its position, using the walker's
/// cheap parent lookup: `PathRef` for a path qualifier (`a` in `a::b`, also
/// inside a longer path or a use group), `CallRef` for what a call calls
/// (`f()`, `a::f()`, `f::<T>()`), else a plain `Reference`.
pub(crate) fn namespace_kind<'t>(
    node: Node<'t>,
    up: &impl crate::walk::Up<'t>,
) -> crate::types::SymbolKind {
    use crate::types::SymbolKind;
    let Some(parent) = up.up(node) else {
        return SymbolKind::Reference;
    };
    let mut callee = node;
    if is_path(parent) {
        if parent.child_by_field_name("path") == Some(node) {
            return SymbolKind::PathRef;
        }
        // the name of `x::name`: a qualifier itself when that path is the
        // path of a longer one or of a use group
        let outer = up.up(parent);
        let qualifies = outer
            .filter(|g| is_path(*g) || g.kind() == "scoped_use_list")
            .and_then(|g| g.child_by_field_name("path"))
            == Some(parent);
        if qualifies {
            return SymbolKind::PathRef;
        }
        if parent.kind() != "scoped_identifier" {
            return SymbolKind::Reference;
        }
        callee = parent;
    }
    let mut above = up.up(callee);
    if let Some(g) = above.filter(|p| p.kind() == "generic_function") {
        callee = g;
        above = up.up(g);
    }
    let called = above.is_some_and(|p| {
        p.kind() == "call_expression" && p.child_by_field_name("function") == Some(callee)
    });
    if called {
        SymbolKind::CallRef
    } else {
        SymbolKind::Reference
    }
}
