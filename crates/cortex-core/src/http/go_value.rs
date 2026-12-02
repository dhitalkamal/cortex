//! Evaluating a go url expression to url parts: string literals, `+`
//! concatenation, `fmt.Sprintf` with a literal format, and package-level
//! constants. Anything else is a hole, never a guess.

use tree_sitter::Node;

use super::go_scope::{find_const, Ctx};
use super::text;
use super::url::Part;
use super::Unit;

// constants defined through other constants; deep enough for real code,
// shallow enough to stop a cycle
const MAX_DEPTH: u32 = 8;

pub(crate) fn eval<'a>(ctx: &Ctx<'a>, unit: &'a Unit, node: Node<'a>, depth: u32) -> Vec<Part> {
    match node.kind() {
        "interpreted_string_literal" => interpreted(unit, node),
        "raw_string_literal" => {
            let s = text(unit, node);
            vec![Part::Lit(
                s.get(1..s.len().saturating_sub(1))
                    .unwrap_or("")
                    .to_string(),
            )]
        }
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
        "parenthesized_expression" => match node.named_child(0) {
            Some(inner) => eval(ctx, unit, inner, depth),
            None => vec![Part::Hole],
        },
        "identifier" if depth < MAX_DEPTH => match find_const(ctx, unit, text(unit, node)) {
            Some((u, value)) => eval(ctx, u, value, depth + 1),
            None => vec![Part::Hole],
        },
        "call_expression" => sprintf(ctx, unit, node, depth).unwrap_or_else(|| vec![Part::Hole]),
        _ => vec![Part::Hole],
    }
}

fn interpreted<'a>(unit: &'a Unit, node: Node<'a>) -> Vec<Part> {
    let mut cur = node.walk();
    node.named_children(&mut cur)
        .map(|c| match c.kind() {
            "interpreted_string_literal_content" => Part::Lit(text(unit, c).to_string()),
            _ => Part::Hole,
        })
        .collect()
}

/// `fmt.Sprintf(format, args...)`: every verb in the format becomes a hole.
fn sprintf<'a>(ctx: &Ctx<'a>, unit: &'a Unit, call: Node<'a>, depth: u32) -> Option<Vec<Part>> {
    let callee = call.child_by_field_name("function")?;
    let is_sprintf = callee.kind() == "selector_expression"
        && callee
            .child_by_field_name("operand")
            .is_some_and(|o| text(unit, o) == "fmt")
        && callee
            .child_by_field_name("field")
            .is_some_and(|f| text(unit, f) == "Sprintf");
    if !is_sprintf {
        return None;
    }
    let format = call.child_by_field_name("arguments")?.named_child(0)?;
    let mut out = Vec::new();
    for part in eval(ctx, unit, format, depth) {
        match part {
            Part::Lit(s) => verbs_to_holes(&s, &mut out),
            Part::Hole => out.push(Part::Hole),
        }
    }
    Some(out)
}

fn verbs_to_holes(s: &str, out: &mut Vec<Part>) {
    let mut lit = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            lit.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            lit.push('%');
            continue;
        }
        while chars.next_if(|c| "+-# 0123456789.*".contains(*c)).is_some() {}
        chars.next();
        out.push(Part::Lit(std::mem::take(&mut lit)));
        out.push(Part::Hole);
    }
    out.push(Part::Lit(lit));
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
