//! Syntax helpers for inference: locating the receiver and member of a
//! member access, and typing `self` / `this`. Pure functions over tree-sitter
//! nodes, no engine state.

use tree_sitter::Node;

/// The type of `self` / `this`: the container of the nearest enclosing method,
/// the same container its definition is recorded under. Closures are walked
/// through (`|| self.go()` still means the method's self); ts arrow functions
/// keep the outer `this` too, so they are walked through as well.
pub(super) fn receiver_type(node: Node, rope: &ropey::Rope) -> Option<String> {
    let mut cur = node.parent();
    while let Some(n) = cur {
        if matches!(
            n.kind(),
            "function_item" | "function_definition" | "method_definition" | "method_declaration"
        ) {
            let name = n.child_by_field_name("name")?;
            return crate::symbol_meta::container_of(name, rope, &crate::walk::Plain);
        }
        cur = n.parent();
    }
    None
}

/// Split a member-access node into its `(receiver, method-name)` nodes, across
/// languages: rust `field_expression` (value/field), python `attribute`
/// (object/attribute), ts `member_expression` (object/property).
pub(super) fn receiver_and_method(access: Node) -> Option<(Node, Node)> {
    match access.kind() {
        "field_expression" => Some((
            access.child_by_field_name("value")?,
            access.child_by_field_name("field")?,
        )),
        "attribute" => Some((
            access.child_by_field_name("object")?,
            access.child_by_field_name("attribute")?,
        )),
        "member_expression" => Some((
            access.child_by_field_name("object")?,
            access.child_by_field_name("property")?,
        )),
        "selector_expression" => Some((
            access.child_by_field_name("operand")?,
            access.child_by_field_name("field")?,
        )),
        _ => None,
    }
}

/// The `(receiver, member)` tokens when `name` is the member of a rust macro
/// token-tree `recv.name` use; the grammar gives no field or call node there.
fn macro_member(name: Node) -> Option<(Node, Node)> {
    if name.kind() != "identifier" || name.parent()?.kind() != "token_tree" {
        return None;
    }
    let recv = name.prev_sibling()?.prev_sibling()?;
    (matches!(recv.kind(), "identifier" | "self") && crate::macro_members::accepts(recv, name))
        .then_some((recv, name))
}

/// Walk up from a node to the method call it participates in, returning the
/// receiver and method-name nodes. A method call is a member access that is
/// itself the function of a call node (rust/ts `call_expression`, python `call`).
pub(super) fn method_call_at(node: Node) -> Option<(Node, Node)> {
    let mut current = Some(node);
    while let Some(n) = current {
        // java: the call node itself carries receiver + method.
        if n.kind() == "method_invocation" {
            if let (Some(obj), Some(name)) = (
                n.child_by_field_name("object"),
                n.child_by_field_name("name"),
            ) {
                return Some((obj, name));
            }
        }
        if let Some(pair) = macro_member(n).filter(|(_, m)| crate::macro_members::is_call(*m)) {
            return Some(pair);
        }
        // rust/python/ts: a member access that is the function of a call node.
        let parent_is_call = matches!(
            n.parent().map(|p| p.kind()),
            Some("call_expression") | Some("call")
        );
        if parent_is_call {
            if let Some(pair) = receiver_and_method(n) {
                return Some(pair);
            }
        }
        current = n.parent();
    }
    None
}

/// Walk up from a node to a rust field read (`recv.field` not in call
/// position), returning the receiver and field-name nodes. A field_expression
/// that is a call's function is a method call, handled by `method_call_at`.
pub(super) fn field_read_at(node: Node) -> Option<(Node, Node)> {
    let mut current = Some(node);
    while let Some(n) = current {
        if let Some(pair) = macro_member(n).filter(|(_, m)| !crate::macro_members::is_call(*m)) {
            return Some(pair);
        }
        if n.kind() == "field_expression" {
            let called = n
                .parent()
                .is_some_and(|p| p.kind() == "call_expression" || p.kind() == "generic_function");
            if called {
                return None;
            }
            let field = n.child_by_field_name("field")?;
            // tuple fields (`t.0`) have no definition to go to
            if field.kind() != "field_identifier" {
                return None;
            }
            return Some((n.child_by_field_name("value")?, field));
        }
        current = n.parent();
    }
    None
}
