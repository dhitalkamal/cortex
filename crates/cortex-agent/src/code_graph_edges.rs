//! The resolved links of the code graph: imports, uses (calls and
//! references, exact and possible) and inheritance.

use std::collections::HashMap;

use cortex_core::index::{Index, Resolution};
use cortex_core::{FileId, Symbol, SymbolRole};

use crate::code_graph::Builder;
use crate::code_graph_types::{Confidence, EdgeKind};

impl Builder<'_> {
    /// File -> def for each import that resolves to a def, and file -> file
    /// for a dynamic import that binds no name.
    pub(crate) fn add_imports(&mut self, index: &Index) {
        let links = index.import_links();
        for (imp, def) in links.bound {
            let (Some(from), Some(to)) = (
                self.paths.get(&imp.file).cloned(),
                self.def_ids.get(&(def.file, def.start_byte)).cloned(),
            ) else {
                continue;
            };
            self.link(
                (&from, &to),
                EdgeKind::Imports,
                Confidence::Exact,
                (imp.file, imp.start_byte),
            );
            self.import_at.insert((to, imp.file, imp.start_byte));
        }
        for (imp, target) in links.files {
            let (Some(from), Some(to)) = (self.paths.get(&imp.file), self.paths.get(&target))
            else {
                continue;
            };
            let (from, to) = (from.clone(), to.clone());
            self.link(
                (&from, &to),
                EdgeKind::Imports,
                Confidence::Exact,
                (imp.file, imp.start_byte),
            );
        }
    }

    /// Calls and references into every def. Exact ones come from the single
    /// resolution pass; possible ones are the name-only member matches.
    pub(crate) fn add_uses(&mut self, defs: &[Symbol], res: &Resolution, index: &Index) {
        let mut possible: HashMap<(FileId, usize), Vec<&Symbol>> = HashMap::new();
        for (u, d) in index.possible_member_uses() {
            possible.entry((d.file, d.start_byte)).or_default().push(u);
        }
        for d in defs {
            let key = (d.file, d.start_byte);
            let Some(to) = self.def_ids.get(&key).cloned() else {
                continue;
            };
            for u in res.usages_of(d) {
                // an import symbol "uses" a rust module along its path: that
                // is the import edge, not a use
                if u.role == SymbolRole::Import
                    || (u.file, u.start_byte) == key
                    || self.import_at.contains(&(to.clone(), u.file, u.start_byte))
                {
                    continue;
                }
                self.use_edge(&to, u, Confidence::Exact);
            }
            let Some(uses) = possible.remove(&key) else {
                continue;
            };
            // a trait method called through a bound or on a tuple is typed
            // like goto types it, so find-usages lists it as exact
            let owned = uses.into_iter().cloned().collect();
            let (typed, rest) = self.agent.engine.split_bound_uses(d, owned);
            for u in &typed {
                self.use_edge(&to, u, Confidence::Exact);
            }
            for u in &rest {
                self.use_edge(&to, u, Confidence::Possible);
            }
        }
    }

    fn use_edge(&mut self, to: &str, u: &Symbol, confidence: Confidence) {
        let Some(from) = self.enclosing(u.file, u.start_byte).cloned() else {
            return;
        };
        let kind = if self.is_call(u.file, u.start_byte) {
            EdgeKind::Calls
        } else {
            EdgeKind::References
        };
        self.link((&from, to), kind, confidence, (u.file, u.start_byte));
    }

    /// Sub type -> super type, evidence at the super type's name.
    pub(crate) fn add_inherits(&mut self, index: &Index) {
        for l in self.agent.engine.inherit_links(index) {
            let (Some(from), Some(to)) = (
                self.def_ids.get(&(l.sub.file, l.sub.start_byte)).cloned(),
                self.def_ids.get(&(l.sup.file, l.sup.start_byte)).cloned(),
            ) else {
                continue;
            };
            self.link(
                (&from, &to),
                EdgeKind::Inherits,
                Confidence::Exact,
                (l.file, l.at),
            );
        }
    }
}
