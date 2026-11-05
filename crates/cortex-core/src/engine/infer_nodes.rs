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

/// The type a rust field access reaches through a declared field type, by
/// rust's auto-deref: `&T` / `&'a mut T` / `Box<T>` / `Rc<T>` / `Arc<T>`
/// reach `T`. Generics drop, a path keeps its last segment. Tuples, arrays
/// and slices have no named type. `Option<T>` and `Vec<T>` do not deref, so
/// they stay themselves (and a field read on them resolves to nothing).
/// Returns the type name and, for a qualified path, its head segment, so the
/// caller can tell `crate::m::T` (this project) from `reqwest::T` (another
/// crate whose `T` merely shares a name with a local one).
pub(super) fn deref_type_name(text: &str) -> Option<(String, Option<String>)> {
    let mut t = text.trim();
    // `&`, `&'a`, `&mut`, `&'a mut`, any number of times
    while let Some(rest) = t.strip_prefix('&') {
        t = rest.trim_start();
        if t.starts_with('\'') {
            t = t
                .split_once(char::is_whitespace)
                .map_or("", |(_, r)| r)
                .trim_start();
        }
        t = t.strip_prefix("mut ").unwrap_or(t).trim_start();
    }
    if t.is_empty() || t.starts_with('(') || t.starts_with('[') {
        return None;
    }
    let (base, args) = match t.split_once('<') {
        Some((b, rest)) => (b.trim(), rest.rsplit_once('>').map(|(a, _)| a)),
        None => (t, None),
    };
    let name = base.rsplit("::").next().unwrap_or(base).trim();
    if matches!(name, "Box" | "Rc" | "Arc") {
        return deref_type_name(first_type_arg(args?)?);
    }
    let head = base
        .split_once("::")
        .map(|(h, _)| h.trim().to_string())
        .filter(|h| !h.is_empty());
    (!name.is_empty()).then(|| (name.to_string(), head))
}

/// The first top-level argument of a generic list (`K, Vec<V>` -> `K`).
fn first_type_arg(args: &str) -> Option<&str> {
    let mut depth = 0usize;
    for (i, c) in args.char_indices() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some(args[..i].trim()),
            _ => {}
        }
    }
    let a = args.trim();
    (!a.is_empty()).then_some(a)
}
