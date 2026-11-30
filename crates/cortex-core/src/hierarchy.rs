//! Definition boundaries for the call hierarchy: which node is the def that
//! encloses a byte, and which node is the body of a named def. Both agree on
//! what counts as a def, including JS/TS functions bound to a variable.

use tree_sitter::{Node, Tree};

use crate::quickfix::is_def_kind;

/// Function-valued expression kinds (the grammar versions differ on
/// `function` vs `function_expression`).
fn is_fn_value(kind: &str) -> bool {
    matches!(
        kind,
        "arrow_function" | "function_expression" | "function" | "generator_function"
    )
}

/// A `const f = () => {}` / `handler = function () {}` binding: the name
/// node of the declarator or class field whose value is `value`.
fn binding_name<'t>(value: Node<'t>) -> Option<Node<'t>> {
    if !is_fn_value(value.kind()) {
        return None;
    }
    let parent = value.parent()?;
    if !matches!(
        parent.kind(),
        "variable_declarator" | "public_field_definition" | "field_definition"
    ) {
        return None;
    }
    if parent.child_by_field_name("value")?.id() != value.id() {
        return None;
    }
    parent
        .child_by_field_name("name")
        .or_else(|| parent.child_by_field_name("property"))
        // a destructuring pattern names no single function
        .filter(|n| !matches!(n.kind(), "object_pattern" | "array_pattern"))
}

/// The name node of `n` when `n` is a definition boundary.
pub(crate) fn def_name<'t>(n: Node<'t>) -> Option<Node<'t>> {
    if is_def_kind(n.kind()) {
        return n.child_by_field_name("name");
    }
    binding_name(n)
}

/// The name-identifier start of the definition enclosing a byte offset, used
/// to map a reference back to the function that contains it (its caller).
/// The innermost def wins, so a nested function owns its own calls.
pub fn enclosing_def_name_start(tree: &Tree, byte: usize) -> Option<usize> {
    enclosing_def_name(tree, byte).map(|(start, _)| start)
}

/// The byte span of the enclosing def's name node.
pub fn enclosing_def_name(tree: &Tree, byte: usize) -> Option<(usize, usize)> {
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        if let Some(name) = def_name(n) {
            return Some((name.start_byte(), name.end_byte()));
        }
        node = n.parent();
    }
    None
}

/// The byte range of the def whose name starts at `name_start`: the node a
/// reference must sit inside to be a call made by that def. For a bound
/// function this is the function value, not the declaration around it.
pub fn def_body_range(tree: &Tree, name_start: usize) -> Option<(usize, usize)> {
    let mut node = tree
        .root_node()
        .descendant_for_byte_range(name_start, name_start);
    while let Some(n) = node {
        if def_name(n).is_some_and(|name| name.start_byte() == name_start) {
            return Some((n.start_byte(), n.end_byte()));
        }
        // the function value is a sibling of its name, not an ancestor
        if let Some(value) = n.child_by_field_name("value") {
            if binding_name(value).is_some_and(|name| name.start_byte() == name_start) {
                return Some((value.start_byte(), value.end_byte()));
            }
        }
        node = n.parent();
    }
    None
}
