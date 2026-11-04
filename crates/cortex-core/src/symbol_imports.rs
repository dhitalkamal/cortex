//! import module paths for symbol extraction: the module a `use`, `from`
//! or `import` statement comes through, and the block scope of a rust `use`.

use ropey::Rope;
use tree_sitter::Node;

use crate::lang::Lang;

/// The groups around an import in its `use` item and the item itself: for
/// `use a::{b::{c}}`, c sits in two scoped_use_lists, giving prefix `a::b`.
pub(crate) fn use_chain<'t>(
    node: Node<'t>,
    text: &dyn Fn(Node) -> String,
) -> (Option<String>, Option<Node<'t>>) {
    let mut parts = Vec::new();
    let mut cur = node;
    let mut decl = None;
    while let Some(parent) = cur.parent() {
        match parent.kind() {
            "scoped_use_list" => {
                if let Some(path) = parent.child_by_field_name("path") {
                    parts.push(text(path));
                }
            }
            "use_list" | "scoped_identifier" | "use_as_clause" | "use_wildcard" => {}
            "use_declaration" => {
                decl = Some(parent);
                break;
            }
            _ => break,
        }
        cur = parent;
    }
    parts.reverse();
    let prefix = (!parts.is_empty()).then(|| parts.join("::"));
    (prefix, decl)
}

/// `head` is a path written inside `node`'s use item; prepend any enclosing
/// group prefix so `use a::{b::c}` reports module `a::b`.
pub(crate) fn join_prefix(prefix: Option<String>, head: String) -> String {
    match prefix {
        Some(outer) => format!("{outer}::{head}"),
        None => head,
    }
}

/// The scope of a rust `use` written inside a block (a fn body); `None` for
/// module-level ones. A `use` at column 0 cannot be inside a block, which
/// skips the costly ancestor walk for most imports.
pub(crate) fn use_scope(decl: Option<Node>) -> Option<(usize, usize)> {
    decl.filter(|d| d.start_position().column > 0)
        .and_then(|d| crate::scope::enclosing_scope(d, Lang::Rust, &crate::walk::Plain))
}

/// The module path a Rust import comes through: for `use a::helper`, `a`; for
/// `use crate::foo::helper`, `crate::foo`. The full prefix (not just the last
/// segment) so path-aware resolution can place it in the module tree.
pub(crate) fn import_module<'t>(node: Node<'t>, rope: &Rope) -> (Option<String>, Option<Node<'t>>) {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    // rust: `use a::name;` -> path is the scoped_identifier's `path`;
    // `use a::{name, ...};` -> path is the enclosing scoped_use_list's `path`.
    if let Some(parent) = node.parent() {
        let own = match parent.kind() {
            "scoped_identifier" => Some(parent.child_by_field_name("path").map(text)),
            // `use a::b as c;` and `use a::{b as c}`: the module is b's path
            "use_as_clause" => parent.child_by_field_name("path").map(|path| {
                if path.kind() == "scoped_identifier" {
                    path.child_by_field_name("path").map(text)
                } else {
                    None
                }
            }),
            "use_list" => Some(None),
            "use_declaration" => return (None, Some(parent)),
            _ => None,
        };
        if let Some(own) = own {
            let (prefix, decl) = use_chain(parent, &text);
            let module = match own {
                Some(head) => Some(join_prefix(prefix, head)),
                None => prefix,
            };
            return (module, decl);
        }
    }
    (import_module_other(node, rope), None)
}

/// The module a non-rust import comes through (see `import_module`).
pub(crate) fn import_module_other(node: Node, rope: &Rope) -> Option<String> {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    // python / typescript: the module is named by the enclosing import statement.
    // python `from foo.bar import x` / `from .foo import x` -> the `module_name`
    // node's text (dots included); ts `import {x} from './foo'` -> the source
    // string's fragment (quotes stripped).
    let mut current = node.parent();
    while let Some(p) = current {
        match p.kind() {
            // go: aliased or not, the module is the spec's quoted path
            "import_spec" => {
                let path = text(p.child_by_field_name("path")?);
                return Some(path.trim_matches(|c| c == '"' || c == '`').to_string());
            }
            "import_from_statement" => return p.child_by_field_name("module_name").map(text),
            // js/ts `export * from "m"`: the module is the source string
            "export_statement" => {
                let src = p.child_by_field_name("source")?;
                return Some(text(src.named_child(0).unwrap_or(src)));
            }
            "import_statement" => {
                let src = p.child_by_field_name("source")?;
                let frag = src.named_child(0).unwrap_or(src);
                return Some(text(frag));
            }
            _ => current = p.parent(),
        }
    }
    None
}
