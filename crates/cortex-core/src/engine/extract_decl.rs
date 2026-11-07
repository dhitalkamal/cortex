//! Python `global` and `nonlocal` declarations that cover a selection. A name
//! declared `global` in an enclosing function is a module binding: the new
//! module-level function sees it, so it is not a parameter. A name declared
//! `nonlocal` lives in an outer function and may be rebound by the selection;
//! a by-value parameter would lose that, so extract refuses it.

use tree_sitter::Node;

/// Which declaration to collect.
#[derive(Clone, Copy)]
pub(super) enum Decl {
    Global,
    Nonlocal,
}

impl Decl {
    fn kind(self) -> &'static str {
        match self {
            Decl::Global => "global_statement",
            Decl::Nonlocal => "nonlocal_statement",
        }
    }
}

/// Names declared `global` in the innermost function around `byte`, or
/// `nonlocal` in any function around it.
pub(super) fn declared_names(root: Node, src: &str, byte: usize, which: Decl) -> Vec<String> {
    let mut out = Vec::new();
    let mut node = root.descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        if n.kind() == "function_definition" {
            if let Some(body) = n.child_by_field_name("body") {
                collect(body, src, which, &mut out);
            }
            // `global` covers only the function that says it; an outer one's
            // `global x` leaves an inner assignment of x local. nonlocal keeps
            // walking: refusing more is the safe side.
            if matches!(which, Decl::Global) {
                break;
            }
        }
        node = n.parent();
    }
    out
}

// declarations of this function only: a nested def or class has its own scope
fn collect(node: Node, src: &str, which: Decl, out: &mut Vec<String>) {
    let mut cur = node.walk();
    for c in node.children(&mut cur) {
        match c.kind() {
            "function_definition" | "class_definition" | "lambda" => {}
            k if k == which.kind() => {
                let mut w = c.walk();
                out.extend(
                    c.children(&mut w)
                        .filter(|i| i.kind() == "identifier")
                        .map(|i| src[i.byte_range()].to_string()),
                );
            }
            _ => collect(c, src, which, out),
        }
    }
}
