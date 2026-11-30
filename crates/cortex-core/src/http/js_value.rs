//! Evaluating a ts/js url expression to url parts: string literals, template
//! strings, `+` concatenation, and consts (same file or imported). Anything
//! else is a hole, never a guess.

use tree_sitter::Node;

use super::js_scope::{find_const, string_content, text, Ctx};
use super::url::Part;
use super::Unit;

// consts defined through other consts; deep enough for real code, shallow
// enough to stop a cycle
const MAX_DEPTH: u32 = 8;

pub(crate) fn eval<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>, depth: u32) -> Vec<Part> {
    match node.kind() {
        "string" => vec![Part::Lit(string_content(unit, node).to_string())],
        "template_string" => template(ctx, unit, node, depth),
        "binary_expression" => {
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
        "parenthesized_expression"
        | "as_expression"
        | "satisfies_expression"
        | "non_null_expression" => match node.named_child(0) {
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

fn template<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>, depth: u32) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut cur = node.walk();
    for child in node.named_children(&mut cur) {
        match child.kind() {
            "string_fragment" => parts.push(Part::Lit(text(unit, child).to_string())),
            "template_substitution" if child.named_child_count() == 1 => {
                if let Some(inner) = child.named_child(0) {
                    parts.extend(eval(ctx, unit, inner, depth));
                }
            }
            // escapes and odd substitutions: not worth decoding
            _ => parts.push(Part::Hole),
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
