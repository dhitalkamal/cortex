//! rust crates a file brings in under a name of its own: `extern crate a as
//! b;`, `pub use a as b;` (and the unrenamed forms). The index decides which
//! of them name workspace crates; this only reads the syntax.

use ropey::Rope;
use tree_sitter::{Node, Tree};

use crate::lang::Lang;

/// (name in this module, original name) for every top-level crate alias.
pub(crate) fn crate_aliases(lang: Lang, tree: &Tree, rope: &Rope) -> Vec<(String, String)> {
    if lang != Lang::Rust {
        return vec![];
    }
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let root = tree.root_node();
    let mut out = Vec::new();
    for item in root.named_children(&mut root.walk()) {
        match item.kind() {
            "extern_crate_declaration" => {
                if let Some(name) = item.child_by_field_name("name") {
                    let alias = item.child_by_field_name("alias").unwrap_or(name);
                    out.push((text(alias), text(name)));
                }
            }
            "use_declaration" => {
                let Some(arg) = item.child_by_field_name("argument") else {
                    continue;
                };
                // only a single-segment path can name a crate
                match arg.kind() {
                    "identifier" => out.push((text(arg), text(arg))),
                    "use_as_clause" => {
                        let path = arg.child_by_field_name("path");
                        let alias = arg.child_by_field_name("alias");
                        if let (Some(path), Some(alias)) = (path, alias) {
                            if path.kind() == "identifier" {
                                out.push((text(alias), text(path)));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}
