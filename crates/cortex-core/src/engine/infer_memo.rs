//! Per-file binding tables for type inference. Building them runs two query
//! passes over the whole file, which is identical for every receiver in that
//! file, so a batch caller (callers) turns the memo on and each file is
//! scanned once. With the memo off every lookup builds a fresh table, so
//! one-off queries behave as before.

use std::collections::HashMap;
use std::sync::Arc;

use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, QueryCursor};

use super::{Engine, FileState, LangState};
use crate::symbols::{self, RopeText, TypedReturn};
use crate::types::FileId;

/// A `let name = <value>` binding: the value node is found again by span
/// and kind, nodes cannot outlive the cursor that produced them.
pub(super) struct ValueBind {
    start: usize,
    end: usize,
    kind: u16,
    pub(super) lo: usize,
    pub(super) hi: usize,
}

impl ValueBind {
    /// The value node again, from the file's tree.
    pub(super) fn node<'t>(&self, root: Node<'t>) -> Option<Node<'t>> {
        let mut n = root.descendant_for_byte_range(self.start, self.end)?;
        loop {
            if n.start_byte() == self.start && n.end_byte() == self.end && n.kind_id() == self.kind
            {
                return Some(n);
            }
            n = n.parent()?;
            if n.start_byte() != self.start || n.end_byte() != self.end {
                return None;
            }
        }
    }
}

/// Typed and value bindings of one file, grouped by variable name in source
/// match order (ties between equal scopes depend on it).
#[derive(Default)]
pub(super) struct FileBinds {
    /// name -> (type, scope lo, scope hi)
    pub(super) typed: HashMap<String, Vec<(String, usize, usize)>>,
    pub(super) values: HashMap<String, Vec<ValueBind>>,
}

/// Everything a batch query shares between inference calls.
#[derive(Default)]
pub(super) struct Memo {
    binds: HashMap<FileId, Arc<FileBinds>>,
    returns: HashMap<FileId, Arc<Vec<TypedReturn>>>,
}

/// Drops the shared tables when it goes out of scope.
pub(super) struct MemoGuard<'e>(&'e Engine);

impl Drop for MemoGuard<'_> {
    fn drop(&mut self) {
        // never panic in drop: a poisoned lock still gets cleared
        let mut m = self.0.binds_memo.lock().unwrap_or_else(|p| p.into_inner());
        *m = None;
    }
}

impl Engine {
    /// Start sharing binding tables across `type_at` calls until the returned
    /// guard drops, on every exit path including a panic.
    pub(super) fn memo_begin(&self) -> MemoGuard<'_> {
        *self.binds_memo.lock().expect("memo lock") = Some(Memo::default());
        MemoGuard(self)
    }

    pub(super) fn file_binds(
        &self,
        file: FileId,
        state: &FileState,
        ls: &LangState,
    ) -> Arc<FileBinds> {
        let mut guard = self.binds_memo.lock().expect("memo lock");
        if let Some(hit) = guard.as_ref().and_then(|m| m.binds.get(&file)) {
            return hit.clone();
        }
        let built = Arc::new(build(state, ls));
        if let Some(m) = guard.as_mut() {
            m.binds.insert(file, built.clone());
        }
        built
    }

    /// The declared return types of one file, scanned once per memo.
    pub(super) fn file_returns(
        &self,
        file: FileId,
        state: &FileState,
        ls: &LangState,
    ) -> Arc<Vec<TypedReturn>> {
        let mut guard = self.binds_memo.lock().expect("memo lock");
        if let Some(hit) = guard.as_ref().and_then(|m| m.returns.get(&file)) {
            return hit.clone();
        }
        let built = Arc::new(symbols::extract_typed_returns(
            &ls.returns,
            &state.tree,
            &state.rope,
        ));
        if let Some(m) = guard.as_mut() {
            m.returns.insert(file, built.clone());
        }
        built
    }
}

fn build(state: &FileState, ls: &LangState) -> FileBinds {
    let mut out = FileBinds::default();
    for (n, ty, lo, hi) in symbols::extract_bindings(&ls.bindings, &state.tree, &state.rope) {
        out.typed.entry(n).or_default().push((ty, lo, hi));
    }
    let names = ls.value_bindings.capture_names();
    let mut cursor = QueryCursor::new();
    let mut it = cursor.matches(
        &ls.value_bindings,
        state.tree.root_node(),
        RopeText { rope: &state.rope },
    );
    while let Some(m) = it.next() {
        let mut name_node = None;
        let mut value_node = None;
        for cap in m.captures {
            match names[cap.index as usize] {
                "name" => name_node = Some(cap.node),
                "value" => value_node = Some(cap.node),
                _ => {}
            }
        }
        let (Some(nn), Some(vn)) = (name_node, value_node) else {
            continue;
        };
        let Some((lo, hi)) = symbols::binding_scope(nn) else {
            continue;
        };
        let name = state.rope.byte_slice(nn.byte_range()).to_string();
        out.values.entry(name).or_default().push(ValueBind {
            start: vn.start_byte(),
            end: vn.end_byte(),
            kind: vn.kind_id(),
            lo,
            hi,
        });
    }
    out
}
