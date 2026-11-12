//! python assignment-like targets: `for`, `with .. as`, comprehension and
//! plain assignment targets bind every plain name inside them, however deeply
//! destructured. The names are collected here rather than spelled out in the
//! tags query.

use tree_sitter::Node;

use crate::lang::Lang;

/// A python `def.pattern` root expands to a `def.binding` per bound name;
/// every other capture passes through.
pub(crate) fn expand<'t, 'q>(
    lang: Lang,
    capture: &'q str,
    node: Node<'t>,
) -> Vec<(Node<'t>, &'q str)> {
    if lang == Lang::Python && capture == "def.pattern" {
        let mut names = Vec::new();
        collect(node, &mut names);
        names.into_iter().map(|n| (n, "def.binding")).collect()
    } else {
        vec![(node, capture)]
    }
}

// attribute and subscript targets (`o.x = 1`, `d[k] = 1`) write through an
// existing object, they bind nothing
fn collect<'t>(node: Node<'t>, out: &mut Vec<Node<'t>>) {
    match node.kind() {
        "identifier" => out.push(node),
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "tuple"
        | "list"
        | "as_pattern_target"
        | "parenthesized_expression" => {
            let mut c = node.walk();
            for child in node.named_children(&mut c) {
                collect(child, out);
            }
        }
        _ => {}
    }
}
