//! lexical scope lookups for symbol extraction: which byte range a
//! definition or local binding is visible in.

use tree_sitter::Node;

use crate::lang::Lang;
use crate::walk::{Plain, Up};

/// The nearest enclosing block a node sits inside - a definition's lexical
/// scope. `None` at module level. Works across languages because Rust/Python
/// use `block` and TypeScript uses `statement_block` for function bodies.
pub(crate) fn enclosing_scope<'t>(
    node: Node<'t>,
    lang: Lang,
    up: &impl Up<'t>,
) -> Option<(usize, usize)> {
    let mut current = up.up(node);
    while let Some(parent) = current {
        match parent.kind() {
            // python: only def and class bodies are scopes; the block of an
            // `if`/`try`/`with`/loop leaves its names in the enclosing scope
            "block" if lang == Lang::Python && !is_python_body(parent, up) => {
                current = up.up(parent);
            }
            "block" | "statement_block" => {
                return Some((parent.start_byte(), parent.end_byte()));
            }
            _ => current = up.up(parent),
        }
    }
    None
}

/// Whether a python `block` is the body of a def or class.
fn is_python_body<'t>(block: Node<'t>, up: &impl Up<'t>) -> bool {
    up.up(block)
        .is_some_and(|p| matches!(p.kind(), "function_definition" | "class_definition"))
}

/// The scope of a local binding (`@def.binding`): the whole enclosing lambda,
/// function or comprehension node (python and typescript), narrowed to the
/// block or loop for typescript const/let. Parameters live outside a function's body block and
/// a lambda has no block, so `enclosing_scope` would miss both.
pub(crate) fn local_binding_scope<'t>(
    node: Node<'t>,
    lang: Lang,
    up: &impl Up<'t>,
) -> Option<(usize, usize)> {
    if let Some(range) = crate::ts_infer_scope::infer_binding_scope(node, up) {
        return Some(range);
    }
    let mut current = up.up(node);
    let mut root = node;
    // set once the walk passes a `var` declaration, which is function scoped
    let mut function_scoped = false;
    // rust: a `let` name is in scope only after its own statement, so the
    // `root()` in `let root = root();` still calls the outer fn
    let mut after_let = None;
    while let Some(parent) = current {
        // rust locals: a `let` lives in its block, a param in its fn or
        // closure, a match / if let / for name in its arm or expression
        if lang == Lang::Rust && matches!(parent.kind(), "let_declaration" | "let_condition") {
            after_let = Some(parent.end_byte());
        }
        if lang == Lang::Rust && is_rust_local_scope(parent.kind()) {
            let lo = after_let.unwrap_or(parent.start_byte());
            return Some((lo, parent.end_byte()));
        }
        // typescript lexical scopes: const/let live in their block, a loop
        // variable in its loop. `var` skips both and runs on to the function.
        match parent.kind() {
            "variable_declaration" => function_scoped = true,
            "statement_block" if !function_scoped => {
                return Some((parent.start_byte(), parent.end_byte()));
            }
            // python also has for_statement but its loop target outlives the
            // loop; only the c-style typescript form has an initializer
            "for_statement"
                if !function_scoped && parent.child_by_field_name("initializer").is_some() =>
            {
                return Some((parent.start_byte(), parent.end_byte()));
            }
            "for_in_statement" => {
                let is_var = parent
                    .child_by_field_name("kind")
                    .is_some_and(|k| k.kind() == "var");
                if !is_var && !function_scoped {
                    return Some((parent.start_byte(), parent.end_byte()));
                }
            }
            _ => {}
        }
        if matches!(
            parent.kind(),
            "lambda"
                | "function_definition"
                | "function_declaration"
                | "function_expression"
                | "arrow_function"
                | "method_definition"
                | "catch_clause"
                | "class_declaration"
                | "abstract_class_declaration"
                | "interface_declaration"
                | "type_alias_declaration"
                | "mapped_type"
                | "conditional_type"
                | "function_signature"
                | "method_signature"
                | "method_declaration"
                | "func_literal"
                | "function_item"
                | "function_signature_item"
                | "impl_item"
                | "struct_item"
                | "enum_item"
                | "trait_item"
                | "type_item"
                | "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression"
        ) || (lang == Lang::Go && is_go_local_scope(parent.kind()))
        {
            return Some((parent.start_byte(), parent.end_byte()));
        }
        root = parent;
        current = up.up(parent);
    }
    // go package level (var/const outside any function): no scope, so the name
    // is visible to every file of the package
    if lang == Lang::Go {
        return None;
    }
    // module level (a `with ... as name`): scope to the whole file, so the name
    // resolves anywhere in it but, being scoped, never leaks to importing files
    Some((root.start_byte(), root.end_byte()))
}

/// Rust nodes that bound a local name.
fn is_rust_local_scope(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "closure_expression"
            | "match_arm"
            | "if_expression"
            | "while_expression"
            | "for_expression"
    )
}

/// Go nodes that bound a local: a block, a statement whose init clause or
/// alias declares names (if, for, switch), or a case clause body.
fn is_go_local_scope(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "type_spec"
            | "if_statement"
            | "for_statement"
            | "expression_switch_statement"
            | "type_switch_statement"
            | "expression_case"
            | "type_case"
            | "default_case"
            | "communication_case"
            | "select_statement"
    )
}

/// The visibility range of a binding: its nearest enclosing block, or, for a
/// parameter, which lives outside the body block, the enclosing function.
pub(crate) fn binding_scope(node: Node) -> Option<(usize, usize)> {
    binding_scope_in(node, &Plain)
}

/// `binding_scope` with a faster parent lookup (see `walk::Walker`).
pub(crate) fn binding_scope_in<'t>(node: Node<'t>, up: &impl Up<'t>) -> Option<(usize, usize)> {
    let mut current = up.up(node);
    while let Some(parent) = current {
        match parent.kind() {
            "block"
            | "statement_block"
            | "function_item"
            | "function_definition"
            | "function_declaration"
            | "method_declaration"
            | "method_definition" => {
                return Some((parent.start_byte(), parent.end_byte()));
            }
            _ => current = up.up(parent),
        }
    }
    None
}
