//! Outgoing call hierarchy: what a function calls. Only callable targets
//! count (functions and methods); a variant, module, parameter or local named
//! in the body is not a call. Method calls (`self.enter_dir()`) are member
//! uses, so they go through the same targeting goto uses: the index's pinned
//! targets first, then the receiver's inferred type.

use std::collections::HashSet;

use super::Engine;
use crate::hierarchy::{def_body_range, enclosing_def_name_start};
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// Outgoing call hierarchy: definitions that `name` calls.
    pub fn callees(&self, file: FileId, name: &str) -> Vec<Symbol> {
        self.callees_at(file, name, None)
    }

    /// `callees` for the def named `name` on 1-based `line`, or the best
    /// callable def of that name when no line is given.
    pub fn callees_at(&self, file: FileId, name: &str, line: Option<usize>) -> Vec<Symbol> {
        let Some(def) = self.call_def(file, name, line) else {
            return vec![];
        };
        let Some(tree) = self.tree_of(file) else {
            return vec![];
        };
        let Some((lo, hi)) = def_body_range(tree, def.start_byte) else {
            return vec![];
        };
        let index = Index::new(&self.graph);
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        // a nested def owns the calls in its own body, not its parent
        let in_body = |s: &&Symbol| {
            s.start_byte >= lo
                && s.start_byte < hi
                && enclosing_def_name_start(tree, s.start_byte) == Some(def.start_byte)
        };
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

    /// The def a call-hierarchy query means. With a line, the def whose name
    /// sits on it; without, the first callable def of that name (a field
    /// `dirs` must not hide a method `dirs`), then any def of that name.
    pub(super) fn call_def(&self, file: FileId, name: &str, line: Option<usize>) -> Option<Symbol> {
        let mut defs: Vec<Symbol> = self
            .graph
            .definitions()
            .into_iter()
            .filter(|d| d.file == file && d.name == name)
            .collect();
        defs.sort_by_key(|d| d.start_byte);
        match line {
            Some(l) => defs.into_iter().find(|d| {
                self.line_of(file, d.start_byte)
                    .is_some_and(|(at, _, _)| at + 1 == l)
            }),
            None => {
                let callable = defs.iter().position(|d| is_callable(d.kind));
                defs.into_iter().nth(callable.unwrap_or(0))
            }
        }
    }
}

fn is_callable(kind: SymbolKind) -> bool {
    matches!(kind, SymbolKind::Function | SymbolKind::Method)
}
