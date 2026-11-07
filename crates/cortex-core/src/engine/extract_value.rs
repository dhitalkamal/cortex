//! Whether an extract selection is an expression whose value the new function
//! must hand back, and the return type it needs. Rust and Go cannot omit the
//! return type; ts may (the compiler infers it), python and js have none.

use super::Engine;
use crate::lang::Lang;
use tree_sitter::Node;

/// How the extracted body is shaped.
pub(super) enum Shape {
    /// a run of statements, or a statement-position call: no value returned
    Statements,
    /// an expression: the function returns it, typed when the language needs it
    Value(Option<String>),
    /// an expression whose type is needed but could not be established
    Unresolved,
}

impl Engine {
    /// The shape of the selection `s..e` (already trimmed). `locals` are the
    /// outer locals it reads with their written types.
    pub(super) fn selection_shape(
        &self,
        file: u32,
        s: usize,
        e: usize,
        locals: &[(String, Option<String>)],
    ) -> Shape {
        let Some(state) = self.files.get(&file) else {
            return Shape::Statements;
        };
        let lang = state.lang;
        if !matches!(
            lang,
            Lang::Rust | Lang::Go | Lang::TypeScript | Lang::Tsx | Lang::JavaScript | Lang::Python
        ) {
            return Shape::Statements;
        }
        let Some(node) = state.tree.root_node().descendant_for_byte_range(s, e) else {
            return Shape::Statements;
        };
        if node.start_byte() != s || node.end_byte() != e || !is_expression(node) {
            return Shape::Statements;
        }
        // `foo()` as a whole statement keeps its statement form unless its
        // type is known (then the value is the function's result)
        let stmt_parent = node
            .parent()
            .is_some_and(|p| p.kind() == "expression_statement");
        if matches!(lang, Lang::Python | Lang::JavaScript) {
            return if stmt_parent {
                Shape::Statements
            } else {
                Shape::Value(None)
            };
        }
        let inferred = self.infer_selection(file, s, e);
        if stmt_parent && inferred.is_none() {
            return Shape::Statements;
        }
        let src = state.rope.to_string();
        let ty = inferred.or_else(|| {
            super::extract_ret::simple_type(lang, node, &src, locals, &|c| {
                self.call_return_primitive(file, c)
            })
        });
        match ty {
            Some(t) => Shape::Value(Some(t)),
            None if matches!(lang, Lang::TypeScript | Lang::Tsx) => Shape::Value(None),
            None => Shape::Unresolved,
        }
    }
}

/// Whether the node is an expression (it has a value) rather than a
/// statement-like form that merely spans the same bytes.
fn is_expression(node: Node) -> bool {
    let k = node.kind();
    !(k.ends_with("_statement")
        || k.ends_with("_declaration")
        || k.ends_with("_definition")
        || k.ends_with("_item")
        || matches!(
            k,
            "assignment"
                | "augmented_assignment"
                | "assignment_expression"
                | "augmented_assignment_expression"
                | "return_expression"
                | "break_expression"
                | "continue_expression"
                | "for_expression"
                | "while_expression"
                | "loop_expression"
                | "comment"
                | "line_comment"
                | "block_comment"
                | "block"
                | "statement_block"
        ))
}
