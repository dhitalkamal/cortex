//! How an inlined value is written at each use: bare when it is a primary
//! expression, in parentheses otherwise.

/// A primary (postfix-level) expression binds tighter than any operator, so
/// it can replace a name anywhere without parentheses: calls, member and
/// field access, indexing, paths, literals, macro calls, and already
/// parenthesized or bracketed values. Kinds cover rust, python, ts/js and go.
/// Not here on purpose: a rust struct literal (needs parentheses in an `if`
/// condition) and a js object literal (`{..}` opening a statement is a block).
pub(super) fn is_primary(kind: &str) -> bool {
    matches!(
        kind,
        "identifier"
            | "call_expression"
            | "call"
            | "field_expression"
            | "member_expression"
            | "attribute"
            | "selector_expression"
            | "index_expression"
            | "subscript"
            | "subscript_expression"
            | "scoped_identifier"
            | "macro_invocation"
            | "try_expression"
            | "parenthesized_expression"
            | "integer_literal"
            | "float_literal"
            | "string_literal"
            | "raw_string_literal"
            | "char_literal"
            | "boolean_literal"
            | "integer"
            | "float"
            | "string"
            | "number"
            | "true"
            | "false"
            | "int_literal"
            | "interpreted_string_literal"
            | "array_expression"
            | "tuple_expression"
            | "list"
            | "array"
    )
}

/// Whether an inlined value can replace a name bare. `await_expression` is
/// primary only in rust (`x.await`, postfix); in ts/js `await x` is a prefix
/// operator and needs parentheses.
pub(super) fn is_primary_value(kind: &str, text: &str) -> bool {
    is_primary(kind) || (kind == "await_expression" && text.ends_with(".await"))
}
