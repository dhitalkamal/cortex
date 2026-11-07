//! Where the Rust `Self` keyword points. `Self` is a builtin to the resolver
//! (it never names a declaration of its own), so goto asks here instead: the
//! nearest enclosing impl, trait or type definition decides what it means.

use tree_sitter::Node;

use super::Engine;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The targets of a `Self` at `byte`, nearest first. In an impl: the type
    /// the impl is for (rust-analyzer's answer), then that type's in-project
    /// declaration when it has one. In a trait: the trait's name. In a
    /// struct, enum or union body: that type. Empty when `byte` is not on a
    /// `Self` or it has no enclosing item.
    pub fn self_keyword_targets(&self, file: FileId, byte: usize) -> Vec<Symbol> {
        let Some(st) = self.files.get(&file).filter(|s| s.lang == Lang::Rust) else {
            return vec![];
        };
        let Some(node) = st.tree.root_node().descendant_for_byte_range(byte, byte) else {
            return vec![];
        };
        if node.byte_range().len() != 4 || st.rope.byte_slice(node.byte_range()) != "Self" {
            return vec![];
        }
        // one lookup per goto, so plain parent() is fine here
        let mut cur = node.parent();
        while let Some(p) = cur {
            match p.kind() {
                "impl_item" => {
                    let Some(ty) = p.child_by_field_name("type") else {
                        return vec![];
                    };
                    let mut out = vec![anchor(file, ty)];
                    if let Some(name) = type_name(ty) {
                        out.extend(self.defs_named_at(file, name));
                    }
                    return out;
                }
                "trait_item" => {
                    return p
                        .child_by_field_name("name")
                        .map(|n| anchor(file, n))
                        .into_iter()
                        .collect();
                }
                "struct_item" | "enum_item" | "union_item" => {
                    return p
                        .child_by_field_name("name")
                        .and_then(|n| self.graph.symbol_at(file, n.start_byte()))
                        .filter(|s| s.role == SymbolRole::Def)
                        .cloned()
                        .into_iter()
                        .collect();
                }
                _ => cur = p.parent(),
            }
        }
        vec![]
    }

    /// What the type name written at `name` resolves to, through the same
    /// graph lookup a cursor on that name would use.
    fn defs_named_at(&self, file: FileId, name: Node) -> Vec<Symbol> {
        self.graph
            .symbol_at(file, name.start_byte())
            .map(|s| self.graph.resolve(s))
            .unwrap_or_default()
    }
}

/// The name identifier of an impl's type: `X`, `a::X`, `X<T>`. None for
/// references, tuples and the like, which have no single declaration.
fn type_name(n: Node) -> Option<Node> {
    match n.kind() {
        "type_identifier" => Some(n),
        "scoped_type_identifier" => n.child_by_field_name("name"),
        "generic_type" => n.child_by_field_name("type").and_then(type_name),
        _ => None,
    }
}

/// A location-only symbol on a node: an impl's type (`for (A, B)` in a
/// multi-line impl header) or a trait's name.
fn anchor(file: FileId, node: Node) -> Symbol {
    Symbol {
        name: "Self".to_string(),
        role: SymbolRole::Ref,
        file,
        start_byte: node.start_byte(),
        end_byte: node.end_byte(),
        scope: None,
        kind: SymbolKind::Reference,
        module: None,
        container: None,
        exported: false,
        attributed: false,
        quiet: true,
        inline_mod: None,
        trait_impl: false,
    }
}
