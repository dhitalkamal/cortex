//! The inferred half of callers: member uses (`cfg.validate()`, `self.x()`)
//! the index did not pin to the def, kept when the receiver's inferred type
//! lands on it. Same resolution callees uses, so callees(F) listing M implies
//! callers(M) listing F (within the cap).

use std::collections::HashSet;

use super::Engine;
use crate::hierarchy::enclosing_def_name_start;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// Most member uses of one name that callers runs inference on. Uses inside
/// a def already known to call the target cost nothing.
const MAX_INFERRED_USES: usize = 64;

impl Engine {
    /// Member uses named like `def` whose receiver infers to `def`, beyond
    /// the exact `have` uses. Capped by count in a stable order:
    /// `self`/`this`/`cls` receivers first (where the index misses most),
    /// then the def's own file, then file id and byte, so the answer never
    /// depends on timing.
    pub(super) fn inferred_member_uses(&self, def: &Symbol, have: &[Symbol]) -> Vec<Symbol> {
        let seen: HashSet<(FileId, usize)> = have.iter().map(|u| (u.file, u.start_byte)).collect();
        let reaches_def = |t: &Symbol| t.file == def.file && t.start_byte == def.start_byte;
        let mut cands: Vec<&Symbol> = self
            .graph
            .symbols()
            .filter(|r| {
                r.role == SymbolRole::MemberRef
                    && r.name == def.name
                    && r.kind != SymbolKind::Field
                    && !seen.contains(&(r.file, r.start_byte))
            })
            .collect();
        cands.sort_by_key(|r| {
            (
                !self.has_self_receiver(r),
                r.file != def.file,
                r.file,
                r.start_byte,
            )
        });
        // a caller is listed once, so a def already known to call the target
        // needs no more inference
        let mut known: HashSet<(FileId, usize)> = have
            .iter()
            .filter_map(|u| self.enclosing_start(u))
            .collect();
        self.memo_begin();
        let mut out = Vec::new();
        let mut budget = MAX_INFERRED_USES;
        for r in cands {
            let owner = self.enclosing_start(r);
            if owner.is_some_and(|o| known.contains(&o)) {
                continue;
            }
            if budget == 0 {
                break;
            }
            budget -= 1;
            if self
                .resolve_method_call(r.file, r.start_byte)
                .iter()
                .any(reaches_def)
            {
                known.extend(owner);
                out.push(r.clone());
            }
        }
        self.memo_end();
        out
    }

    fn enclosing_start(&self, u: &Symbol) -> Option<(FileId, usize)> {
        let tree = self.tree_of(u.file)?;
        enclosing_def_name_start(tree, u.start_byte).map(|s| (u.file, s))
    }
}
