//! rust `impl` and `trait` blocks of a file: their byte ranges and the trait
//! they implement (or are). The index uses them to keep `Self::Assoc` inside
//! its own impl and to link a trait's associated types to its impls.

use ropey::Rope;
use tree_sitter::{Node, Tree};

use crate::lang::Lang;

#[derive(Debug, Clone)]
pub struct RustBlock {
    pub lo: usize,
    pub hi: usize,
    /// the implemented trait's name and the byte where it is written; for a
    /// `trait` block, its own name. None for an inherent impl.
    pub trait_name: Option<(String, usize)>,
    pub is_trait: bool,
    /// `impl<H> Tr for H`: the impl's type is one of its own parameters
    pub blanket: bool,
}

pub(crate) fn rust_blocks(lang: Lang, tree: &Tree, rope: &Rope) -> Vec<RustBlock> {
    if lang != Lang::Rust {
        return vec![];
    }
    let mut out = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "impl_item" => out.push(RustBlock {
                lo: n.start_byte(),
                hi: n.end_byte(),
                trait_name: n
                    .child_by_field_name("trait")
                    .and_then(type_name)
                    .map(|t| (rope.byte_slice(t.byte_range()).to_string(), t.start_byte())),
                is_trait: false,
                blanket: is_blanket(n, rope),
            }),
            "trait_item" => out.push(RustBlock {
                lo: n.start_byte(),
                hi: n.end_byte(),
                trait_name: n
                    .child_by_field_name("name")
                    .map(|t| (rope.byte_slice(t.byte_range()).to_string(), t.start_byte())),
                is_trait: true,
                blanket: false,
            }),
            // blocks live among items: walk item containers only, not
            // expressions (an impl in a fn body sits in its block)
            "source_file" | "mod_item" | "declaration_list" | "function_item" | "block" => {
                stack.extend(n.named_children(&mut n.walk()));
            }
            _ => {}
        }
    }
    out.sort_by_key(|b| b.lo);
    out
}

/// The name identifier of a trait path: `Tr`, `a::Tr`, `Tr<S>`.
fn type_name(n: Node) -> Option<Node> {
    match n.kind() {
        "type_identifier" => Some(n),
        "scoped_type_identifier" => n.child_by_field_name("name"),
        "generic_type" => n.child_by_field_name("type").and_then(type_name),
        _ => None,
    }
}

/// Whether an impl's type is a bare type parameter of that impl.
fn is_blanket(n: Node, rope: &Rope) -> bool {
    let (Some(ty), Some(params)) = (
        n.child_by_field_name("type"),
        n.child_by_field_name("type_parameters"),
    ) else {
        return false;
    };
    if ty.kind() != "type_identifier" {
        return false;
    }
    let name = rope.byte_slice(ty.byte_range());
    params.named_children(&mut params.walk()).any(|p| {
        let id = if p.kind() == "type_identifier" {
            Some(p)
        } else {
            p.child_by_field_name("name")
                .or_else(|| p.named_child(0))
                .filter(|c| c.kind() == "type_identifier")
        };
        id.is_some_and(|id| rope.byte_slice(id.byte_range()) == name)
    })
}
