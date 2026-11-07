//! A method called on a value typed by a generic parameter (`T: Layer<S>`,
//! `self.inner` with `inner: Inner`) is the bound trait's method.

use tree_sitter::Node;

use super::Engine;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The bound traits' declarations of `member` for a value of type `ty`
    /// used at `at`. `None` when `ty` is no type parameter in scope there
    /// (the caller looks up a type's methods instead); an empty list when it
    /// is one but no bound is a project trait declaring the method.
    pub(super) fn bound_methods(
        &self,
        file: FileId,
        at: Node,
        ty: &str,
        member: &str,
    ) -> Option<Vec<Symbol>> {
        let rope = &self.files.get(&file)?.rope;
        let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
        let mut is_param = false;
        let mut bounds: Vec<Node> = Vec::new();
        let mut cur = at.parent();
        while let Some(item) = cur {
            if matches!(item.kind(), "function_item" | "impl_item" | "trait_item") {
                if let Some(params) = item.child_by_field_name("type_parameters") {
                    for p in params.named_children(&mut params.walk()) {
                        if p.kind() == "type_parameter"
                            && p.child_by_field_name("name").is_some_and(|l| text(l) == ty)
                        {
                            is_param = true;
                            bounds.extend(p.child_by_field_name("bounds"));
                        }
                    }
                }
                for w in item.named_children(&mut item.walk()) {
                    if w.kind() != "where_clause" {
                        continue;
                    }
                    for pred in w.named_children(&mut w.walk()) {
                        let named = pred
                            .child_by_field_name("left")
                            .is_some_and(|l| text(l) == ty);
                        if named {
                            bounds.extend(pred.child_by_field_name("bounds"));
                        }
                    }
                }
            }
            cur = item.parent();
        }
        if !is_param {
            return None;
        }
        let mut out: Vec<Symbol> = Vec::new();
        for list in bounds {
            for b in list.named_children(&mut list.walk()) {
                let Some(name) = trait_name_node(b) else {
                    continue;
                };
                for t in self.trait_defs_named(file, name.start_byte(), &text(name)) {
                    out.extend(self.trait_method(&t, member));
                }
            }
        }
        out.sort_by_key(|s| (s.file, s.start_byte));
        out.dedup_by_key(|s| (s.file, s.start_byte));
        Some(out)
    }

    /// The trait definitions a name written at a byte resolves to.
    fn trait_defs_named(&self, file: FileId, byte: usize, name: &str) -> Vec<Symbol> {
        let probe = Symbol {
            name: name.to_string(),
            role: SymbolRole::Ref,
            file,
            start_byte: byte,
            end_byte: byte,
            scope: None,
            kind: SymbolKind::TypeRef,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        };
        self.graph
            .resolve(&probe)
            .into_iter()
            .filter(|d| d.kind == SymbolKind::Trait)
            .collect()
    }

    /// The fn `member` declared inside the trait `t`'s own block.
    fn trait_method(&self, t: &Symbol, member: &str) -> Option<Symbol> {
        let blocks = self.graph.rust_blocks_of(t.file);
        let block = blocks.iter().find(|b| {
            b.is_trait
                && b.trait_name
                    .as_ref()
                    .is_some_and(|(_, at)| *at == t.start_byte)
        })?;
        self.graph
            .symbols_of(t.file)
            .find(|s| {
                s.role == SymbolRole::Def
                    && s.name == member
                    && matches!(s.kind, SymbolKind::Function | SymbolKind::Method)
                    && block.lo <= s.start_byte
                    && s.start_byte < block.hi
            })
            .cloned()
    }
}

/// The name node of a bound: `Tr`, `a::Tr`, `Tr<S>`; lifetimes and `?Sized`
/// have none.
fn trait_name_node(n: Node) -> Option<Node> {
    match n.kind() {
        "type_identifier" => Some(n),
        "scoped_type_identifier" => n.child_by_field_name("name"),
        "generic_type" => n.child_by_field_name("type").and_then(trait_name_node),
        _ => None,
    }
}
