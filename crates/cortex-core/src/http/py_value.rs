//! Evaluating a python url expression to url parts: string literals, f-strings,
//! `+` concatenation, implicit concatenation, and constants (same file or
//! imported). Anything else is a hole, never a guess.

use tree_sitter::Node;

use super::py_scope::{find_const, Ctx};
use super::text;
use super::url::Part;
use super::Unit;

// constants defined through other constants; deep enough for real code,
// shallow enough to stop a cycle
const MAX_DEPTH: u32 = 8;

pub(crate) fn eval<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>, depth: u32) -> Vec<Part> {
    match node.kind() {
        "string" => string(ctx, unit, node, depth),
        "concatenated_string" => {
            let mut cur = node.walk();
            node.named_children(&mut cur)
                .flat_map(|s| eval(ctx, unit, s, depth))
                .collect()
        }
        "binary_operator" => {
            let op = node.child_by_field_name("operator");
            let (Some(l), Some(r), true) = (
                node.child_by_field_name("left"),
                node.child_by_field_name("right"),
                op.is_some_and(|o| text(unit, o) == "+"),
            ) else {
                return vec![Part::Hole];
            };
            let mut parts = eval(ctx, unit, l, depth);
            parts.extend(eval(ctx, unit, r, depth));
            parts
        }
        "parenthesized_expression" => match node.named_child(0) {
            Some(inner) => eval(ctx, unit, inner, depth),
            None => vec![Part::Hole],
        },
        "identifier" if depth < MAX_DEPTH => match find_const(ctx, unit, text(unit, node)) {
            Some((u, value)) => eval(ctx, u, value, depth + 1),
            None => vec![Part::Hole],
        },
        _ => vec![Part::Hole],
    }
}

fn string<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>, depth: u32) -> Vec<Part> {
    let mut cur = node.walk();
    let children: Vec<Node> = node.children(&mut cur).collect();
    let prefix = children
        .iter()
        .find(|c| c.kind() == "string_start")
        .map_or("", |c| text(unit, *c))
        .to_ascii_lowercase();
    // bytes are not urls
    if prefix.contains('b') {
        return vec![Part::Hole];
    }
    let raw = prefix.contains('r');
    let mut parts = Vec::new();
    for child in children {
        match child.kind() {
            "string_content" => {
                let s = text(unit, child);
                if !raw && s.contains('\\') {
                    parts.push(Part::Hole);
                } else {
                    parts.push(Part::Lit(s.to_string()));
                }
            }
            "interpolation" => match child.child_by_field_name("expression") {
                Some(e) => parts.extend(eval(ctx, unit, e, depth)),
                None => parts.push(Part::Hole),
            },
            // `{{` and `}}` in an f-string are one literal brace
            "escape_interpolation" => {
                parts.push(Part::Lit(text(unit, child).chars().take(1).collect()));
            }
            "escape_sequence" => parts.push(Part::Hole),
            _ => {}
        }
    }
    parts
}

/// The text of a literal with no holes, e.g. a method name.
pub(crate) fn literal<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>) -> Option<String> {
    let mut out = String::new();
    for part in eval(ctx, unit, node, 0) {
        match part {
            Part::Lit(s) => out.push_str(&s),
            Part::Hole => return None,
        }
    }
    Some(out)
}
