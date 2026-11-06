//! Tuples as receivers: `(a, b).layer(s)` is the method of the impl for a
//! tuple of that arity, and `let (a, b) = self;` in such an impl types `a`
//! and `b` by the impl's tuple elements.

use tree_sitter::Node;

use super::Engine;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The fns named `member` in impls for a tuple of `arity` elements.
    pub(super) fn tuple_impl_methods(&self, member: &str, arity: usize) -> Vec<Symbol> {
        let mut out: Vec<Symbol> = self
            .graph
            .symbols()
            .filter(|s| {
                s.role == SymbolRole::Def
                    && s.name == member
                    && matches!(s.kind, SymbolKind::Function | SymbolKind::Method)
            })
            .filter(|s| self.in_tuple_impl(s, arity))
            .cloned()
            .collect();
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    fn in_tuple_impl(&self, def: &Symbol, arity: usize) -> bool {
        let Some(state) = self.files.get(&def.file) else {
            return false;
        };
        let Some(block) = self
            .graph
            .rust_blocks_of(def.file)
            .iter()
            .filter(|b| !b.is_trait && b.lo <= def.start_byte && def.start_byte < b.hi)
            .min_by_key(|b| b.hi - b.lo)
        else {
            return false;
        };
        state
            .tree
            .root_node()
            .descendant_for_byte_range(block.lo, block.hi)
            .filter(|n| n.kind() == "impl_item")
            .and_then(|n| n.child_by_field_name("type"))
            .is_some_and(|t| t.kind() == "tuple_type" && t.named_child_count() == arity)
    }

    /// The type of `a` in `let (a, b) = self;` inside an impl for a tuple
    /// type: the element at a's position, when it is a bare type name.
    pub(super) fn destructured_self_element(&self, file: FileId, recv: Node) -> Option<String> {
        if recv.kind() != "identifier" {
            return None;
        }
        let rope = &self.files.get(&file)?.rope;
        let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
        let name = text(recv);
        let mut cur = recv.parent();
        let mut found = None;
        while let Some(block) = cur {
            if block.kind() == "block" {
                // the nearest earlier destructuring `let` that binds the name
                for stmt in block.named_children(&mut block.walk()) {
                    if stmt.start_byte() >= recv.start_byte() || stmt.kind() != "let_declaration" {
                        continue;
                    }
                    let (Some(pat), Some(val)) = (
                        stmt.child_by_field_name("pattern"),
                        stmt.child_by_field_name("value"),
                    ) else {
                        continue;
                    };
                    if pat.kind() != "tuple_pattern" || val.kind() != "self" {
                        continue;
                    }
                    let pos = pat
                        .named_children(&mut pat.walk())
                        .position(|e| e.kind() == "identifier" && text(e) == name);
                    if let Some(i) = pos {
                        found = Some(i);
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            cur = block.parent();
        }
        let index = found?;
        let mut up = recv.parent();
        while let Some(n) = up {
            if n.kind() == "impl_item" {
                let ty = n.child_by_field_name("type")?;
                if ty.kind() != "tuple_type" {
                    return None;
                }
                let elem = ty.named_child(index)?;
                return (elem.kind() == "type_identifier").then(|| text(elem));
            }
            up = n.parent();
        }
        None
    }
}
