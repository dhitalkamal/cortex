//! Variables bound by patterns: `if let Some(x) = e`, `while let`,
//! `let Some(x) = e else`, `match e { Ok(x) => .. }`, `for x in coll`,
//! `let (a, b) = e` and unannotated closure parameters. Found by walking up
//! from the use, so only goto-time code pays for it.

use tree_sitter::Node;

use super::infer_nodes::receiver_and_method;
use super::infer_wrap::{closure_param, loop_element, split_layer, tuple_field};
use super::Engine;
use crate::types::FileId;

/// A binder found for a name: its type (`None` when not provable, the binder
/// still shadows outer ones) and the byte span it is visible in.
pub(super) type Binder = (Option<String>, usize);

impl Engine {
    /// The innermost pattern binder of `name` visible at `node`.
    pub(super) fn pattern_binder(
        &self,
        file: FileId,
        name: &str,
        node: Node,
        depth: usize,
    ) -> Option<Binder> {
        let state = self.files.get(&file)?;
        let rope = &state.rope;
        let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
        let use_at = node.start_byte();
        let (mut child, mut cur) = (node, node.parent());
        while let Some(p) = cur {
            let span = p.end_byte() - p.start_byte();
            let found: Option<Option<String>> = match p.kind() {
                "function_item" => return None,
                "if_expression" | "while_expression" => {
                    let cond = p.child_by_field_name("condition")?;
                    let in_cond = child.id() == cond.id();
                    let mut lets = Vec::new();
                    let_conditions(cond, &mut lets);
                    lets.retain(|l| !in_cond || l.end_byte() <= use_at);
                    lets.into_iter().rev().find_map(|l| {
                        let ty = self.infer_expr(file, l.child_by_field_name("value")?, depth + 1);
                        bind(
                            l.child_by_field_name("pattern")?,
                            name,
                            ty.as_deref(),
                            &text,
                        )
                    })
                }
                "match_arm" => {
                    let arm_pat = p.child_by_field_name("pattern")?;
                    let head = arm_pat.named_child(0)?;
                    let scrutinee = p.parent().and_then(|b| b.parent()).and_then(|m| {
                        (m.kind() == "match_expression")
                            .then(|| m.child_by_field_name("value"))
                            .flatten()
                    });
                    let ty = scrutinee.and_then(|s| self.infer_expr(file, s, depth + 1));
                    // a use inside the pattern itself is no use of its binding
                    (use_at >= head.end_byte())
                        .then(|| bind(head, name, ty.as_deref(), &text))
                        .flatten()
                }
                "for_expression" => {
                    let pat = p.child_by_field_name("pattern")?;
                    let body = p.child_by_field_name("body")?;
                    if child.id() == body.id() {
                        let ty = p
                            .child_by_field_name("value")
                            .and_then(|v| self.infer_expr(file, v, depth + 1))
                            .and_then(|t| loop_element(&t));
                        bind(pat, name, ty.as_deref(), &text)
                    } else {
                        None
                    }
                }
                "closure_expression" => self.closure_binder(file, p, name, child, depth, &text),
                "block" => self.block_binder(file, p, name, child, depth, &text),
                _ => None,
            };
            if let Some(ty) = found {
                return Some((ty, span));
            }
            child = p;
            cur = p.parent();
        }
        None
    }

    /// A closure parameter named `name` (unannotated), typed from the
    /// receiver the closure is passed to.
    fn closure_binder(
        &self,
        file: FileId,
        closure: Node,
        name: &str,
        child: Node,
        depth: usize,
        text: &dyn Fn(Node) -> String,
    ) -> Option<Option<String>> {
        let params = closure.child_by_field_name("parameters")?;
        if child.id() == params.id() {
            return None;
        }
        let args = closure.parent().filter(|a| a.kind() == "arguments");
        let item = args
            .and_then(|a| a.parent())
            .filter(|c| c.kind() == "call_expression")
            .and_then(|c| receiver_and_method(c.child_by_field_name("function")?))
            .and_then(|(recv, method)| {
                let ty = self.infer_expr(file, recv, depth + 1)?;
                closure_param(&ty, &text(method))
            });
        let mut cursor = params.walk();
        for param in params.named_children(&mut cursor) {
            // an annotated parameter is a plain `parameter` node: leave it
            // to the declared-type bindings
            if param.kind() == "parameter" {
                continue;
            }
            if let Some(ty) = bind(param, name, item.as_deref(), text) {
                return Some(ty);
            }
        }
        None
    }

    /// A `let` pattern (`let (a, b) = e`, `let Some(x) = e else {..}`) in
    /// block `block`, before the statement `child` that holds the use.
    fn block_binder(
        &self,
        file: FileId,
        block: Node,
        name: &str,
        child: Node,
        depth: usize,
        text: &dyn Fn(Node) -> String,
    ) -> Option<Option<String>> {
        let mut found = None;
        let mut cursor = block.walk();
        for stmt in block.named_children(&mut cursor) {
            if stmt.start_byte() >= child.start_byte() {
                break;
            }
            if stmt.kind() != "let_declaration" {
                continue;
            }
            let Some(pat) = stmt.child_by_field_name("pattern") else {
                continue;
            };
            if pat.kind() == "identifier" {
                continue;
            }
            let ty = stmt
                .child_by_field_name("value")
                .and_then(|v| self.infer_expr(file, v, depth + 1));
            if let Some(t) = bind(pat, name, ty.as_deref(), text) {
                found = Some(t);
            }
        }
        found
    }
}

/// Collect the `let` conditions of an `if`/`while` condition, in order.
fn let_conditions<'t>(cond: Node<'t>, out: &mut Vec<Node<'t>>) {
    match cond.kind() {
        "let_condition" => out.push(cond),
        "let_chain" | "binary_expression" | "parenthesized_expression" => {
            let mut cursor = cond.walk();
            for c in cond.named_children(&mut cursor) {
                let_conditions(c, out);
            }
        }
        _ => {}
    }
}

/// Whether `pat` binds `name`, and its type given the matched value's type.
/// `Some(None)`: it binds the name but the type is unknown.
fn bind(
    pat: Node,
    name: &str,
    ty: Option<&str>,
    text: &dyn Fn(Node) -> String,
) -> Option<Option<String>> {
    let hit = |t: Option<&str>| Some(t.map(str::to_string));
    match pat.kind() {
        "identifier" | "shorthand_field_identifier" => (text(pat) == name).then(|| hit(ty))?,
        "tuple_struct_pattern" => {
            let ctor = pat.child_by_field_name("type").map(text);
            let inner = match (ctor.as_deref(), ty.and_then(split_layer)) {
                (Some("Some"), Some(("Option", t))) | (Some("Ok"), Some(("Result", t))) => {
                    (t != "_").then_some(t)
                }
                _ => None,
            };
            let mut cursor = pat.walk();
            let type_id = pat.child_by_field_name("type").map(|t| t.id());
            let found = pat
                .named_children(&mut cursor)
                .filter(|c| Some(c.id()) != type_id)
                .find_map(|c| bind(c, name, inner, text));
            found
        }
        "tuple_pattern" => {
            let mut cursor = pat.walk();
            let mut rest = false;
            for (i, c) in pat.named_children(&mut cursor).enumerate() {
                if c.kind() == "remaining_field_pattern" {
                    rest = true;
                    continue;
                }
                let elem = if rest {
                    None
                } else {
                    ty.and_then(|t| tuple_field(t, i))
                };
                if let Some(h) = bind(c, name, elem.as_deref(), text) {
                    return Some(h);
                }
            }
            None
        }
        // `mut x`, `&x`, `ref x`, `x @ pat`, or-patterns, struct patterns:
        // the binding is somewhere inside, with the same (or no) type
        "mut_pattern" | "reference_pattern" | "ref_pattern" => {
            let mut cursor = pat.walk();
            let found = pat
                .named_children(&mut cursor)
                .find_map(|c| bind(c, name, ty, text));
            found
        }
        "struct_pattern" | "or_pattern" | "slice_pattern" | "captured_pattern"
        | "field_pattern" => {
            let skip = pat.child_by_field_name("type").map(|t| t.id());
            let mut cursor = pat.walk();
            let found = pat
                .named_children(&mut cursor)
                .filter(|c| Some(c.id()) != skip)
                .find_map(|c| bind(c, name, None, text));
            found
        }
        _ => None,
    }
}
