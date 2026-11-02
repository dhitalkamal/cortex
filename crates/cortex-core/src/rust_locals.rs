//! rust local names: a pattern (`let`, parameter, closure parameter, match arm,
//! `if let`, `for`) binds every lowercase identifier inside it. tree-sitter
//! patterns nest freely, so the names are collected here rather than spelled
//! out in the tags query.

use ropey::Rope;
use tree_sitter::Node;

use crate::lang::Lang;

/// One capture as the extractor sees it: a rust `def.pattern` root expands to
/// a `def.binding` per bound name; every other capture passes through.
pub(crate) fn expand<'t, 'q>(
    lang: Lang,
    capture: &'q str,
    node: Node<'t>,
    rope: &Rope,
) -> Vec<(Node<'t>, &'q str)> {
    if lang == Lang::Rust && capture == "def.pattern" {
        let mut names = Vec::new();
        collect(node, rope, &mut names);
        names.into_iter().map(|n| (n, "def.binding")).collect()
    } else {
        vec![(node, capture)]
    }
}

// the identifiers a pattern binds. skipped: the type of a tuple-struct or
// struct pattern (`Some` in `Some(x)`), paths (`Foo::Bar`), and names that
// start uppercase (unit variants and constants like `None`, `MAX`)
fn collect<'t>(node: Node<'t>, rope: &Rope, out: &mut Vec<Node<'t>>) {
    match node.kind() {
        "identifier" | "shorthand_field_identifier" => {
            let first = rope.byte_slice(node.byte_range()).chars().next();
            if first.is_some_and(|c| c.is_lowercase() || c == '_') {
                out.push(node);
            }
            return;
        }
        "scoped_identifier" => return,
        _ => {}
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        let is_type = matches!(node.kind(), "tuple_struct_pattern" | "struct_pattern")
            && node.child_by_field_name("type") == Some(child);
        if !is_type {
            collect(child, rope, out);
        }
    }
}
