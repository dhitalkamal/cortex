//! `recv.into()` on a project type: rust-analyzer lands on the `from` of the
//! `impl From<T> for U` behind it. The target type `U` is not inferred here,
//! so only a type with exactly one such impl in the project gets an answer.

use super::infer_nodes::method_call_at;
use super::infer_wrap::canon_type;
use super::Engine;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The `from` fn of the one `impl From<T> for _` where `T` is the type of
    /// the receiver of the `.into()` call at `byte`; empty when the call is
    /// something else, the receiver has no known type, or several impls fit.
    pub fn into_call_targets(&self, file: FileId, byte: usize) -> Vec<Symbol> {
        let Some(state) = self.files.get(&file) else {
            return vec![];
        };
        let Some(node) = state.tree.root_node().descendant_for_byte_range(byte, byte) else {
            return vec![];
        };
        let Some((recv, member)) =
            method_call_at(node).filter(|(_, m)| m.start_byte() <= byte && byte <= m.end_byte())
        else {
            return vec![];
        };
        if state.rope.byte_slice(member.byte_range()) != "into" {
            return vec![];
        }
        let Some(ty) = self
            .infer_expr(file, recv, 0)
            .and_then(|t| self.through_alias(file, recv.start_byte(), &t))
        else {
            return vec![];
        };
        let mut impls: Vec<Symbol> = self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::Def && s.kind == SymbolKind::Method)
            .filter(|s| s.name == "from")
            .filter(|s| self.impl_source_type(s).as_deref() == Some(ty.as_str()))
            .cloned()
            .collect();
        impls.sort_by_key(|s| (s.file, s.start_byte));
        if impls.len() == 1 {
            impls
        } else {
            vec![]
        }
    }

    /// `T` for a `from` fn declared in `impl From<T> for U`, as the last path
    /// segment of the type argument; none for a reference type, which is a
    /// different impl.
    fn impl_source_type(&self, from: &Symbol) -> Option<String> {
        let st = self.files.get(&from.file)?;
        let mut n = st
            .tree
            .root_node()
            .descendant_for_byte_range(from.start_byte, from.start_byte)?;
        while n.kind() != "impl_item" {
            n = n.parent()?;
        }
        let tr = n.child_by_field_name("trait")?;
        let text = st.rope.byte_slice(tr.byte_range()).to_string();
        let arg = text.trim().strip_prefix("From<")?.strip_suffix('>')?.trim();
        if arg.starts_with('&') {
            return None;
        }
        // the same canonical form receiver types are carried in
        canon_type(arg, &|h| self.is_project_path_head(h))
    }
}
