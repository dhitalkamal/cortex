//! Incoming call hierarchy: the defs whose body uses `name`. Exact uses come
//! from the graph; member calls whose receiver type the index could not pin
//! (`self.x()` in a class the index did not narrow) get the same inferred-type
//! resolution callees uses, for `self`/`this`/`cls` receivers only and under a
//! fixed count cap, so the answer never depends on timing.

use std::collections::HashSet;

use super::Engine;
use crate::hierarchy::enclosing_def_name;
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// Most `self`/`this` member uses of one name that callers runs inference on.
const MAX_INFERRED_USES: usize = 64;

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
            let have: HashSet<(FileId, usize)> =
                uses.iter().map(|u| (u.file, u.start_byte)).collect();
            let reaches_def = |t: &Symbol| t.file == def.file && t.start_byte == def.start_byte;
            // the index's precise targets are already in `uses`. Inference is
            // the expensive path, so it runs only for `self`/`this`/`cls`
            // receivers, where the index misses most. Other receivers
            // (`dir.display()`, `a.b.c()`) can cost seconds each (a pytest
            // fixture receiver took 1.5s) and are left to the index. Capped
            // by count in a stable order: the def's own file first, then
            // file id and byte
            let mut cands: Vec<&Symbol> = self
                .graph
                .symbols()
                .filter(|r| {
                    r.role == SymbolRole::MemberRef
                        && r.name == def.name
                        && r.kind != SymbolKind::Field
                        && !have.contains(&(r.file, r.start_byte))
                        && self.has_self_receiver(r)
                })
                .collect();
            cands.sort_by_key(|r| (r.file != def.file, r.file, r.start_byte));
            cands.truncate(MAX_INFERRED_USES);
            for r in cands {
                if self
                    .resolve_method_call(r.file, r.start_byte)
                    .iter()
                    .any(reaches_def)
                {
                    uses.push(r.clone());
                }
            }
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
    fn has_self_receiver(&self, r: &Symbol) -> bool {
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
