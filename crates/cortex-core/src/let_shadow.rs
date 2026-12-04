//! which names a rust function rebinds, and where. A let initializer only
//! types a receiver when no other binder of the same name sits between the
//! let and the use, so one walk per function lists every binder with the end
//! of the scope it lives in; the answer for a function is kept for all of
//! its receivers.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ropey::Rope;
use tree_sitter::Node;

use crate::let_shadow_macros::token_binders;
use crate::walk::Up;

/// name -> (start byte of the binder, end byte of its scope)
type Binders = HashMap<String, Vec<(usize, usize)>>;

/// Binder lists per function, keyed by the function's byte range.
#[derive(Default)]
pub(crate) struct Shadows {
    by_fn: RefCell<HashMap<(usize, usize), Rc<Binders>>>,
}

/// The nearest enclosing `fn` item of a node.
pub(crate) fn fn_of<'t>(node: Node<'t>, up: &impl Up<'t>) -> Option<Node<'t>> {
    let mut cur = up.up(node);
    while let Some(n) = cur {
        if n.kind() == "function_item" {
            return Some(n);
        }
        cur = up.up(n);
    }
    None
}

impl Shadows {
    /// Whether another binder of `name` starts in `[lo, at)` while its scope
    /// still covers `at`. Over-collecting only keeps a receiver untyped.
    pub(crate) fn shadowed(
        &self,
        func: Node,
        name: &str,
        lo: usize,
        at: usize,
        rope: &Rope,
    ) -> bool {
        let key = (func.start_byte(), func.end_byte());
        let binders = self
            .by_fn
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| Rc::new(collect(func, rope)))
            .clone();
        binders
            .get(name)
            .is_some_and(|v| v.iter().any(|&(s, end)| s >= lo && s < at && end > at))
    }
}

/// Nodes that bound the names bound inside them.
fn is_scope(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "closure_expression"
            | "block"
            | "match_arm"
            | "for_expression"
            | "if_expression"
            | "while_expression"
    )
}

fn collect(func: Node, rope: &Rope) -> Binders {
    let mut out = Binders::new();
    let mut cursor = func.walk();
    let mut stack = vec![(func, func.end_byte())];
    while let Some((n, outer)) = stack.pop() {
        let scope = if is_scope(n.kind()) {
            n.end_byte()
        } else {
            outer
        };
        match n.kind() {
            "let_declaration" | "parameter" | "for_expression" | "match_arm" | "let_condition" => {
                if let Some(p) = n.child_by_field_name("pattern") {
                    names_in(p, scope, rope, &mut out);
                }
            }
            "closure_parameters" => names_in(n, scope, rope, &mut out),
            "token_tree" => {
                for (name, start) in token_binders(n, rope) {
                    out.entry(name).or_default().push((start, n.end_byte()));
                }
            }
            _ => {}
        }
        for child in n.children(&mut cursor) {
            stack.push((child, scope));
        }
    }
    out
}

/// Every identifier inside a pattern, as a binder of `scope`.
fn names_in(pattern: Node, scope: usize, rope: &Rope, out: &mut Binders) {
    let mut cursor = pattern.walk();
    let mut stack = vec![pattern];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "identifier" | "shorthand_field_identifier") {
            out.entry(rope.byte_slice(n.byte_range()).to_string())
                .or_default()
                .push((n.start_byte(), scope));
        }
        stack.extend(n.children(&mut cursor));
    }
}
