//! Incoming call hierarchy: the defs whose body uses `name`. Exact uses come
//! from the graph; member calls whose receiver type the index could not pin
//! (`self.x()` in a class the index did not narrow, `cfg.x()` on a typed
//! param or local) get the same inferred-type resolution callees uses (see
//! callers_infer.rs), under a fixed count cap, so the answer never depends
//! on timing.

use std::collections::HashSet;

use super::Engine;
use crate::hierarchy::enclosing_def_name;
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// Incoming call hierarchy: definitions that call `name`.
    pub fn callers(&self, file: FileId, name: &str) -> Vec<Symbol> {
        self.callers_at(file, name, None)
    }

    /// `callers` for the def named `name` on 1-based `line`, or the best
    /// callable def of that name when no line is given.
    pub fn callers_at(&self, file: FileId, name: &str, line: Option<usize>) -> Vec<Symbol> {
        let Some(def) = self.call_def(file, name, line) else {
            return vec![];
        };
        let index = Index::new(&self.graph);
        let mut uses = self.graph.usages_in(&index, &def);
        if matches!(def.kind, SymbolKind::Method | SymbolKind::Function) {
            uses.extend(self.inferred_member_uses(&def, &uses));
            uses.sort_by_key(|u| (u.file, u.start_byte));
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for u in uses {
            let Some(tree) = self.tree_of(u.file) else {
                continue;
            };
            let Some((start, end)) = enclosing_def_name(tree, u.start_byte) else {
                continue;
            };
            let caller = match self.graph.symbol_at(u.file, start) {
                Some(s) if s.role == SymbolRole::Def => s.clone(),
                // `#private` and 'string' method names carry no graph def
                _ => self.name_only_def(u.file, start, end),
            };
            if seen.insert((caller.file, caller.start_byte)) {
                out.push(caller);
            }
        }
        out
    }

    /// A method def built from its name node, for names the graph does not
    /// index (`#p() {}`, `'a-b'() {}`). Not added to the graph, so these
    /// never show up as unused.
    fn name_only_def(&self, file: FileId, start: usize, end: usize) -> Symbol {
        let name = self
            .files
            .get(&file)
            .map(|f| f.rope.byte_slice(start..end).to_string())
            .unwrap_or_default();
        Symbol {
            name: name.trim_matches(['\'', '"']).to_string(),
            role: SymbolRole::Def,
            file,
            start_byte: start,
            end_byte: end,
            scope: None,
            kind: SymbolKind::Method,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: false,
            inline_mod: None,
            trait_impl: false,
        }
    }

    /// Whether the member use is `self.x` / `this.x` / `cls.x`: the receiver
    /// is the enclosing class, which inference resolves cheaply and well.
    pub(super) fn has_self_receiver(&self, r: &Symbol) -> bool {
        let Some(state) = self.files.get(&r.file) else {
            return false;
        };
        let Some(node) = state
            .tree
            .root_node()
            .descendant_for_byte_range(r.start_byte, r.start_byte)
        else {
            return false;
        };
        let Some(parent) = node.parent() else {
            return false;
        };
        let recv = ["object", "value", "operand"]
            .iter()
            .find_map(|f| parent.child_by_field_name(f));
        recv.is_some_and(|n| {
            matches!(
                state.rope.byte_slice(n.byte_range()).to_string().as_str(),
                "self" | "this" | "cls"
            )
        })
    }
}
