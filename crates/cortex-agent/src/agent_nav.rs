//! Navigation queries: goto-definition and find-usages, as locations an
//! agent or an editor can act on.

use cortex_core::{FileId, Symbol};

use crate::agent::Agent;
use crate::types::Location;

impl Agent {
    pub fn goto_definition(&self, file: FileId, byte: usize) -> Vec<Location> {
        // A plain symbol under the cursor resolves through the graph; a method
        // call (nothing captured there) resolves by the receiver's type.
        let via_graph: Vec<Location> = match self.engine.graph().symbol_at(file, byte) {
            Some(s) => self
                .engine
                .graph()
                .resolve(s)
                .iter()
                .map(|d| self.location(d))
                .collect(),
            None => vec![],
        };
        if !via_graph.is_empty() {
            return via_graph;
        }
        self.engine
            .resolve_method_call(file, byte)
            .iter()
            .map(|d| self.location(d))
            .collect()
    }
    /// Call sites of the def at a position, then the import lines that bring
    /// it into other files, tagged `kind: "import"`.
    pub fn find_usages(&self, file: FileId, byte: usize) -> Vec<Location> {
        let Some(d) = self.def_at(file, byte) else {
            return vec![];
        };
        let graph = self.engine.graph();
        let imports = graph.importers(&d).into_iter().map(|i| Location {
            kind: Some("import"),
            ..self.location(&i)
        });
        self.usage_locations(&d)
            .into_iter()
            .chain(imports)
            .collect()
    }
    /// Exact uses first, then member uses (`x.name`) whose receiver type is
    /// unknown, tagged `kind: "maybe"`. They are listed so a method is never
    /// reported dead while a same-named call exists, but tagged so callers
    /// can tell them from resolved uses. Rename never touches them.
    pub(crate) fn usage_locations(&self, def: &Symbol) -> Vec<Location> {
        let graph = self.engine.graph();
        let exact = graph.usages(def).into_iter().map(|u| self.location(&u));
        let maybe = graph.possible_usages(def).into_iter().map(|u| Location {
            kind: Some("maybe"),
            ..self.location(&u)
        });
        exact.chain(maybe).collect()
    }
}
