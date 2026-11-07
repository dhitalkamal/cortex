//! The type of a call argument, for the parameters of a created function.

use super::extract_check::written_type;
use super::Engine;
use crate::index::Index;
use crate::lang::Lang;
use crate::types::{FileId, SymbolKind};

impl Engine {
    /// The type of the argument expression at `s..e`: the written type of a
    /// local (so primitives count), else what inference knows. `None` when
    /// neither does.
    pub(super) fn arg_type(&self, file: FileId, s: usize, e: usize) -> Option<String> {
        let state = self.files.get(&file)?;
        let node = state.tree.root_node().descendant_for_byte_range(s, e)?;
        if node.kind() != "identifier" || node.start_byte() != s || node.end_byte() != e {
            return self.infer_selection(file, s, e);
        }
        let name = state.rope.byte_slice(s..e).to_string();
        let index = Index::new(&self.graph);
        let written = self
            .graph
            .symbol_at(file, s)
            .and_then(|r| {
                index
                    .resolve(r)
                    .into_iter()
                    .find(|t| t.file == file && t.kind == SymbolKind::Binding)
            })
            .and_then(|b| written_type(&state.tree, &state.rope, b.start_byte));
        if state.lang == Lang::Rust {
            return written;
        }
        written.or_else(|| self.type_of(file, &name, s))
    }
}
