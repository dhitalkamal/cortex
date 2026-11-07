//! The type of simple arithmetic and comparison expressions, for the return
//! type of an extracted function. Only cases that are certain: arithmetic
//! between operands of one numeric type, and comparisons (always bool).
//! Anything else is left to the caller to refuse.

use crate::lang::Lang;
use tree_sitter::Node;

/// What is known of an operand.
enum Ty {
    Known(String),
    /// an integer or float literal: takes the type of the other operand
    Number,
}

/// The type of the expression `node`, `None` when not certain.
pub(super) fn simple_type(
    lang: Lang,
    node: Node,
    src: &str,
    locals: &[(String, Option<String>)],
    call_ret: &dyn Fn(Node) -> Option<String>,
) -> Option<String> {
    match ty_of(lang, node, src, locals, call_ret)? {
        Ty::Known(t) => Some(t),
        Ty::Number => None,
    }
}

type CallRet<'a> = &'a dyn Fn(Node) -> Option<String>;

fn ty_of(
    lang: Lang,
    node: Node,
    src: &str,
    locals: &[(String, Option<String>)],
    call_ret: CallRet,
) -> Option<Ty> {
    let text = &src[node.byte_range()];
    match node.kind() {
        "parenthesized_expression" => {
            let inner = node.named_child(0)?;
            ty_of(lang, inner, src, locals, call_ret)
        }
        "identifier" => locals
            .iter()
            .find(|(n, _)| n == text)
            .and_then(|(_, t)| t.clone())
            .map(Ty::Known),
        "call_expression" | "call" | "method_call_expression" => call_ret(node).map(Ty::Known),
        "integer_literal" | "float_literal" | "int_literal" | "number" => Some(Ty::Number),
        "binary_expression" => {
            let op = &src[node.child_by_field_name("operator")?.byte_range()];
            if matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") {
                return Some(Ty::Known(bool_name(lang).into()));
            }
            // && and || are bool only where operands must be bool
            if matches!(op, "&&" | "||") && matches!(lang, Lang::Rust | Lang::Go) {
                return Some(Ty::Known("bool".into()));
            }
            let l = ty_of(
                lang,
                node.child_by_field_name("left")?,
                src,
                locals,
                call_ret,
            )?;
            let r = ty_of(
                lang,
                node.child_by_field_name("right")?,
                src,
                locals,
                call_ret,
            )?;
            arithmetic(lang, op, l, r)
        }
        _ => None,
    }
}

fn arithmetic(lang: Lang, op: &str, l: Ty, r: Ty) -> Option<Ty> {
    if !matches!(op, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^") {
        return None;
    }
    let t = match (l, r) {
        (Ty::Known(a), Ty::Known(b)) if a == b => a,
        (Ty::Known(a), Ty::Number) | (Ty::Number, Ty::Known(a)) => a,
        _ => return None,
    };
    // string concatenation is a plain `+` in go and ts only
    let string_concat = op == "+" && t == "string" && !matches!(lang, Lang::Rust);
    (is_numeric(lang, &t) || string_concat).then_some(Ty::Known(t))
}

fn bool_name(lang: Lang) -> &'static str {
    if matches!(lang, Lang::TypeScript | Lang::Tsx) {
        "boolean"
    } else {
        "bool"
    }
}

fn is_numeric(lang: Lang, t: &str) -> bool {
    match lang {
        Lang::Rust => matches!(
            t,
            "u8" | "u16"
                | "u32"
                | "u64"
                | "u128"
                | "usize"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "i128"
                | "isize"
                | "f32"
                | "f64"
        ),
        Lang::Go => matches!(
            t,
            "int"
                | "int8"
                | "int16"
                | "int32"
                | "int64"
                | "uint"
                | "uint8"
                | "uint16"
                | "uint32"
                | "uint64"
                | "float32"
                | "float64"
        ),
        _ => t == "number",
    }
}
