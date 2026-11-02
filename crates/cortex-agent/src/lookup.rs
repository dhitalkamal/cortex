//! Name lookup for the name-based tools: a `symbol` in a file is its
//! definition there when it has one, otherwise a use of the name (a reference
//! or an import), so a tool can be asked from a file that only uses the name.

use cortex_core::FileId;

use crate::Agent;

impl Agent {
    /// The byte of `name` in `file`: its definition there, else the first use.
    pub fn locate_use(&self, file: FileId, name: &str) -> Option<usize> {
        if let Some(byte) = self.locate(file, name) {
            return Some(byte);
        }
        let graph = self.engine.graph();
        graph
            .references()
            .into_iter()
            .chain(graph.imports_named(name))
            .filter(|s| s.file == file && s.name == name)
            .map(|s| s.start_byte)
            .min()
    }
}
