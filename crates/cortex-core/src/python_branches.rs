//! Python defs that exist once per branch of a conditional: the same function
//! or class defined in each arm of an `if`/`elif`/`else` or `try`/`except`.
//! Only one arm runs, so a call may reach any of them; treating them like
//! cfg twins keeps the shadowed arms from reading as unused.

use ropey::Rope;
use tree_sitter::Node;

use crate::walk::Up;

/// Whether the def named by `node` has a same-named def (function or class)
/// directly in a sibling branch of the same `if` or `try` statement.
pub(crate) fn is_branch_twin<'t>(node: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> bool {
    let Some(item) = up.up(node) else {
        return false;
    };
    if !matches!(item.kind(), "function_definition" | "class_definition") {
        return false;
    }
    let Some(block) = up.up(item).filter(|b| b.kind() == "block") else {
        return false;
    };
    let Some(root) = conditional_root(block, up) else {
        return false;
    };
    let name = rope.byte_slice(node.byte_range()).to_string();
    let mut found = false;
    for_each_branch_block(root, |b| {
        if b.id() == block.id() {
            return;
        }
        let mut c = b.walk();
        for stmt in b.named_children(&mut c) {
            if matches!(stmt.kind(), "function_definition" | "class_definition")
                && stmt
                    .child_by_field_name("name")
                    .is_some_and(|n| rope.byte_slice(n.byte_range()) == name.as_str())
            {
                found = true;
            }
        }
    });
    found
}

// the if_statement or try_statement a branch block belongs to
fn conditional_root<'t>(block: Node<'t>, up: &impl Up<'t>) -> Option<Node<'t>> {
    let mut cur = up.up(block)?;
    while matches!(
        cur.kind(),
        "elif_clause" | "else_clause" | "except_clause" | "finally_clause"
    ) {
        cur = up.up(cur)?;
    }
    matches!(cur.kind(), "if_statement" | "try_statement").then_some(cur)
}

// every branch block of an if/try statement: its own body plus the bodies of
// elif/else/except/finally clauses
fn for_each_branch_block<'t>(root: Node<'t>, mut f: impl FnMut(Node<'t>)) {
    let mut c = root.walk();
    for child in root.named_children(&mut c) {
        match child.kind() {
            "block" => f(child),
            "elif_clause" | "else_clause" | "except_clause" | "finally_clause" => {
                let mut cc = child.walk();
                for b in child.named_children(&mut cc) {
                    if b.kind() == "block" {
                        f(b);
                    }
                }
            }
            _ => {}
        }
    }
}
