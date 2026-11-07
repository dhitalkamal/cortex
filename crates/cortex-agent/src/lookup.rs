//! Name lookup for the name-based tools: a `symbol` in a file is its
//! definition there when it has one, otherwise a use of the name (a reference
//! or an import), so a tool can be asked from a file that only uses the name.

use cortex_core::FileId;

use crate::Agent;

impl Agent {
    /// The byte of `name` in `file`. With `line` (1-based), the occurrence of
    /// the name on that line, definition or use. Without it, the definition in
    /// the file, else its first use.
    pub fn locate_use(&self, file: FileId, name: &str, line: Option<usize>) -> Option<usize> {
        let graph = self.engine.graph();
        let mut occurrences: Vec<usize> = graph
            .definitions()
            .into_iter()
            .chain(graph.references())
            .chain(graph.imports_named(name))
            .filter(|s| s.file == file && s.name == name)
            .map(|s| s.start_byte)
            .collect();
        occurrences.sort_unstable();
        // member uses (`self.x`, `obj.m()`, `pkg.F`) come last, so a name the
        // file defines or references plainly resolves exactly as before
        let mut members: Vec<usize> = graph
            .member_refs_in(file)
            .into_iter()
            .filter(|s| s.name == name)
            .map(|s| s.start_byte)
            .collect();
        members.sort_unstable();
        occurrences.extend(members);
        if let Some(line) = line {
            return occurrences.into_iter().find(|&b| {
                self.engine
                    .line_of(file, b)
                    .is_some_and(|(l, _, _)| l + 1 == line)
            });
        }
        self.locate(file, name)
            .or_else(|| occurrences.first().copied())
    }
}
