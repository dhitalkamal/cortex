//! Which definition a byte sits in, for reports that walk the reference
//! graph from definition to definition (dead code).

use super::Engine;
use crate::hierarchy::enclosing_def_name_start;
use crate::types::FileId;

impl Engine {
    /// The name start of the innermost def around a byte offset, the key a
    /// definition symbol has (`Symbol::start_byte`). `None` at file level.
    pub fn enclosing_def(&self, file: FileId, byte: usize) -> Option<usize> {
        enclosing_def_name_start(self.tree_of(file)?, byte)
    }
}
