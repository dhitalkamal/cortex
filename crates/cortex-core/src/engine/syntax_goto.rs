//! Goto targets that come from the shape of the syntax rather than from a
//! captured name: a lifetime goes to the generic list that declares it, an
//! associated type written through its trait (`Service<R, Response = X>`,
//! `<T as Service<R>>::Error`) goes to that trait's declaration.

use tree_sitter::Node;

use super::Engine;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The targets of a lifetime or an associated-type name at `byte`; empty
    /// when `byte` is neither. One lookup per goto, so `parent()` is fine.
    pub fn syntax_targets(&self, file: FileId, byte: usize) -> Vec<Symbol> {
        let Some(st) = self.files.get(&file).filter(|s| s.lang == Lang::Rust) else {
            return vec![];
        };
        let Some(node) = st.tree.root_node().descendant_for_byte_range(byte, byte) else {
            return vec![];
        };
        let text = |n: Node| st.rope.byte_slice(n.byte_range()).to_string();
        match node.kind() {
            "identifier" if node.parent().is_some_and(|p| p.kind() == "lifetime") => {
                lifetime_decl(node, &text)
                    .map(|n| vec![anchor(file, n)])
                    .unwrap_or_default()
            }
            "type_identifier" => match trait_name_of(node) {
                Some(tr) => self.trait_assoc_type(file, tr, &text(node)),
                None => vec![],
            },
            _ => vec![],
        }
    }

    /// The `type name;` of the trait that the node `tr` names.
    fn trait_assoc_type(&self, file: FileId, tr: Node, name: &str) -> Vec<Symbol> {
        let Some(sym) = self.graph.symbol_at(file, tr.start_byte()) else {
            return vec![];
        };
        let mut out = Vec::new();
        for t in self
            .graph
            .resolve(sym)
            .into_iter()
            .filter(|t| t.kind == SymbolKind::Trait)
        {
            let Some(block) = self
                .graph
                .rust_blocks_of(t.file)
                .iter()
                .find(|b| b.is_trait && b.lo <= t.start_byte && t.start_byte < b.hi)
            else {
                continue;
            };
            out.extend(
                self.graph
                    .symbols_of(t.file)
                    .filter(|s| {
                        s.role == SymbolRole::Def
                            && s.kind == SymbolKind::TypeAlias
                            && s.name == name
                            && block.lo <= s.start_byte
                            && s.start_byte < block.hi
                    })
                    .cloned(),
            );
        }
        out
    }
}

/// The `'a` parameter, in the nearest enclosing generic list, that declares
/// the lifetime named by the identifier `node`.
fn lifetime_decl<'t>(node: Node<'t>, text: &dyn Fn(Node) -> String) -> Option<Node<'t>> {
    let name = text(node);
    let mut cur = node.parent();
    while let Some(n) = cur {
        if let Some(params) = n.child_by_field_name("type_parameters") {
            let mut walk = params.walk();
            let found = params
                .named_children(&mut walk)
                .filter(|c| c.kind() == "lifetime_parameter")
                .find(|c| {
                    c.child_by_field_name("name")
                        .and_then(|l| l.named_child(0))
                        .is_some_and(|id| text(id) == name)
                });
            if found.is_some() {
                return found;
            }
        }
        cur = n.parent();
    }
    None
}

/// The node naming the trait an associated-type name belongs to, when `node`
/// is `Name` in `Trait<.., Name = X>` or in `<T as Trait<..>>::Name`.
fn trait_name_of(node: Node) -> Option<Node> {
    let parent = node.parent()?;
    let generic = match parent.kind() {
        "type_binding" if parent.child_by_field_name("name") == Some(node) => {
            parent.parent()?.parent()?
        }
        "scoped_type_identifier" if parent.child_by_field_name("name") == Some(node) => {
            let bracketed = parent
                .child_by_field_name("path")
                .filter(|p| p.kind() == "bracketed_type")?;
            let mut walk = bracketed.walk();
            let qualified = bracketed
                .named_children(&mut walk)
                .find(|c| c.kind() == "qualified_type")?;
            qualified.child_by_field_name("alias")?
        }
        _ => return None,
    };
    let named = match generic.kind() {
        "generic_type" => generic.child_by_field_name("type")?,
        _ => generic,
    };
    match named.kind() {
        "type_identifier" => Some(named),
        "scoped_type_identifier" => named.child_by_field_name("name"),
        _ => None,
    }
}

/// A location-only symbol on a node.
fn anchor(file: FileId, node: Node) -> Symbol {
    Symbol {
        name: String::new(),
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
