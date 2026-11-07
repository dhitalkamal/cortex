//! The "create function" fix for a call to a missing function: the stub takes
//! one parameter per argument of the call. An identifier argument keeps its
//! name, other arguments become arg1, arg2, ... by position. Typed languages
//! get the argument's known type; an unknown one is marked in the title.

use ropey::Rope;
use tree_sitter::{Node, Tree};

use crate::lang::Lang;

/// One argument of the call: the parameter name, the byte range its type is
/// inferred from, and a fixed type when the syntax decides it.
struct Arg {
    name: String,
    range: (usize, usize),
    ty: Option<String>,
}

/// The fix title and stub text for the missing function `name` referenced at
/// `byte`. `arg_type` infers the type of the expression at a byte range.
/// `None` when the call has an argument a stub cannot mirror (go `xs...`).
pub fn create_function(
    lang: Lang,
    tree: &Tree,
    rope: &Rope,
    byte: usize,
    name: &str,
    arg_type: &dyn Fn(usize, usize) -> Option<String>,
) -> Option<(String, String)> {
    let args = call_args(lang, tree, rope, byte)?;
    let mut unknown = false;
    let params: Vec<(String, Option<String>)> = args
        .into_iter()
        .map(|a| {
            let ty = a.ty.or_else(|| arg_type(a.range.0, a.range.1));
            unknown |= ty.is_none();
            (a.name, ty)
        })
        .collect();
    let typed = !matches!(lang, Lang::Python | Lang::JavaScript);
    // names-only languages have nothing to check
    let note = if typed && unknown {
        " (check parameter types)"
    } else {
        ""
    };
    let stub = lang.function_stub_with(name, &params);
    Some((format!("Create function `{name}`{note}"), stub))
}

/// The arguments of the call whose callee holds `byte`. Empty when `byte` is
/// not a call's callee (a function passed as a value).
fn call_args(lang: Lang, tree: &Tree, rope: &Rope, byte: usize) -> Option<Vec<Arg>> {
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        let callee = match n.kind() {
            "call_expression" | "call" => n.child_by_field_name("function"),
            "method_call_expression" => n.child_by_field_name("name"),
            _ => None,
        };
        if let Some(c) = callee {
            if c.start_byte() <= byte && byte < c.end_byte() {
                let list = n.child_by_field_name("arguments")?;
                return collect(lang, list, rope);
            }
        }
        node = n.parent();
    }
    Some(vec![])
}

fn collect(lang: Lang, list: Node, rope: &Rope) -> Option<Vec<Arg>> {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let mut out: Vec<Arg> = Vec::new();
    let mut cur = list.walk();
    for (i, a) in list
        .named_children(&mut cur)
        .filter(|c| !c.kind().contains("comment"))
        .enumerate()
    {
        let pos = format!("arg{}", i + 1);
        let range = (a.start_byte(), a.end_byte());
        let arg = match a.kind() {
            // identifiers keep their name
            "identifier" => Arg {
                name: text(a),
                range,
                ty: None,
            },
            // python keyword argument: the keyword names the parameter
            "keyword_argument" => {
                let value = a.child_by_field_name("value")?;
                Arg {
                    name: text(a.child_by_field_name("name")?),
                    range: (value.start_byte(), value.end_byte()),
                    ty: None,
                }
            }
            "list_splat" => rest("*args", range),
            "dictionary_splat" => rest("**kwargs", range),
            "spread_element" => Arg {
                ty: matches!(lang, Lang::TypeScript | Lang::Tsx).then(|| "any[]".to_string()),
                ..rest("...args", range)
            },
            // go `xs...` spreads a slice: no plain parameter mirrors it
            "variadic_argument" => return None,
            _ => Arg {
                name: pos,
                range,
                ty: None,
            },
        };
        // a repeated argument name cannot be a second parameter
        let arg = if out.iter().any(|o| o.name == arg.name) && !arg.name.starts_with(['*', '.']) {
            Arg {
                name: format!("arg{}", i + 1),
                ..arg
            }
        } else {
            arg
        };
        out.push(arg);
    }
    Some(out)
}

/// A rest parameter: no single type to infer.
fn rest(name: &str, range: (usize, usize)) -> Arg {
    Arg {
        name: name.into(),
        range,
        ty: Some("any".into()),
    }
}
