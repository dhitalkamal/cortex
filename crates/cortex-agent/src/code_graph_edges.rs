//! The resolved links of the code graph: imports, uses (calls and
//! references, exact and possible) and inheritance.

use std::collections::{HashMap, HashSet};

use cortex_core::index::{Index, Resolution};
use cortex_core::{FileId, Symbol, SymbolRole};

use crate::code_graph::Builder;
use crate::code_graph_types::{AmbiguousUse, Confidence, EdgeKind};

/// A name-only member use with more targets than this is too vague to draw.
const MAX_POSSIBLE_CANDIDATES: usize = 3;

impl Builder<'_> {
    /// File -> def for each import that resolves to a def, and file -> file
    /// for a dynamic import that binds no name and for a go import.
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
        for (file, at, target) in self.agent.engine.go_import_links(index) {
            let (Some(from), Some(to)) = (self.paths.get(&file), self.paths.get(&target)) else {
                continue;
            };
            let (from, to) = (from.clone(), to.clone());
            self.link(
                (&from, &to),
                EdgeKind::Imports,
                Confidence::Exact,
                (file, at),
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
        let mut guesses = HashMap::new();
        let mut exact_at: HashSet<(FileId, usize)> = HashSet::new();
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
                exact_at.insert((u.file, u.start_byte));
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
                exact_at.insert((u.file, u.start_byte));
                self.use_edge(&to, u, Confidence::Exact);
            }
            for u in rest {
                guesses
                    .entry((u.file, u.start_byte))
                    .or_insert_with(|| (u, Vec::new()))
                    .1
                    .push(to.clone());
            }
        }
        self.add_guesses(guesses, &exact_at);
    }

    /// Possible edges of each name-only use, even when the same use already
    /// has an exact edge (find-usages lists both). With more candidates than
    /// `MAX_POSSIBLE_CANDIDATES` it emits no edges and is recorded as
    /// ambiguous, unless it already has an exact edge: then nothing is added.
    fn add_guesses(
        &mut self,
        guesses: HashMap<(FileId, usize), (Symbol, Vec<String>)>,
        exact_at: &HashSet<(FileId, usize)>,
    ) {
        for (u, targets) in guesses.into_values() {
            if targets.len() <= MAX_POSSIBLE_CANDIDATES {
                for to in &targets {
                    self.use_edge(to, &u, Confidence::Possible);
                }
                continue;
            }
            if exact_at.contains(&(u.file, u.start_byte)) {
                continue;
            }
            let Some(from) = self.enclosing(u.file, u.start_byte).cloned() else {
                continue;
            };
            let Some(path) = self.paths.get(&u.file).cloned() else {
                continue;
            };
            let (line, column) = self.spot(u.file, u.start_byte);
            self.ambiguous.push(AmbiguousUse {
                from,
                name: u.name.clone(),
                candidates: targets.len(),
                path,
                line,
                column,
            });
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
