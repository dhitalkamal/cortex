//! Outgoing call hierarchy: what a function calls. Only callable targets
//! count (functions and methods); a variant, module, parameter or local named
//! in the body is not a call. Method calls (`self.enter_dir()`) are member
//! uses, so they go through the same targeting goto uses: the index's pinned
//! targets first, then the receiver's inferred type.

use std::collections::HashSet;

use super::Engine;
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// Outgoing call hierarchy: definitions that `name` calls.
    pub fn callees(&self, file: FileId, name: &str) -> Vec<Symbol> {
        let Some(def) = self
            .graph
            .definitions()
            .into_iter()
            .find(|d| d.file == file && d.name == name)
        else {
            return vec![];
        };
        let Some(tree) = self.tree_of(file) else {
            return vec![];
        };
        let Some((lo, hi)) = crate::hierarchy::enclosing_def_range(tree, def.start_byte) else {
            return vec![];
        };
        let index = Index::new(&self.graph);
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let in_body = |s: &&Symbol| s.start_byte >= lo && s.start_byte < hi;
        for r in self.graph.symbols_of(file).filter(in_body) {
            let targets: Vec<Symbol> = match r.role {
                SymbolRole::Ref => index.resolve(r).into_iter().cloned().collect(),
                // a field read (`self.n`) is not a call
                SymbolRole::MemberRef if r.kind != SymbolKind::Field => {
                    let pinned = index.member_targets(r).precise;
                    if pinned.is_empty() {
                        self.resolve_method_call(file, r.start_byte)
                    } else {
                        pinned.into_iter().cloned().collect()
                    }
                }
                _ => continue,
            };
            for t in targets {
                if is_callable(t.kind) && seen.insert((t.file, t.start_byte)) {
                    out.push(t);
                }
            }
        }
        out
    }
}

fn is_callable(kind: SymbolKind) -> bool {
    matches!(kind, SymbolKind::Function | SymbolKind::Method)
}
