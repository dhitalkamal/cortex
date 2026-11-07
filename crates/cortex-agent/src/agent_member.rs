//! Member uses (`self.x`, `obj.m()`, `pkg.F`) as a starting point: which def
//! one reaches, and which same-named member uses a def cannot be sure of.

use cortex_core::index::Index;
use cortex_core::{FileId, Symbol};

use crate::agent::Agent;
use crate::types::Location;

impl Agent {
    /// The one def the member use at `byte` reaches, from the pinned member
    /// targets or the receiver's type. `None` when there is no member use
    /// there or the target is ambiguous: nothing here guesses between defs.
    pub(crate) fn member_target(&self, file: FileId, byte: usize) -> Option<Symbol> {
        let mut defs = self.engine.graph().member_definitions(file, byte);
        if defs.is_empty() {
            defs = self.engine.resolve_method_call(file, byte);
        }
        if defs.len() == 1 {
            defs.pop()
        } else {
            None
        }
    }

    /// Member uses that may reach `def` but whose receiver type is unknown.
    /// Rename leaves them unchanged, so it reports them.
    pub(crate) fn unverified_uses(&self, def: &Symbol) -> Vec<Location> {
        let graph = self.engine.graph();
        let index = Index::new(graph);
        let (_, rest) = self
            .engine
            .split_bound_uses(def, graph.possible_usages_in(&index, def));
        rest.iter()
            .map(|u| Location {
                kind: Some("maybe"),
                ..self.location(u)
            })
            .collect()
    }
}
