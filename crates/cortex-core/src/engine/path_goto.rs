//! A rust path segment under the cursor that names a crate or a module
//! (`grep` in `grep::x`, `assets` in `use crate::assets::*`): the written path
//! up to and including that segment, for the index to look up as a module.

use super::Engine;
use crate::lang::Lang;
use crate::types::FileId;

impl Engine {
    /// The path text through the identifier at `byte` when it is a segment of
    /// a path or a `use` path, enclosing use groups included
    /// (`use a::{b::c}` at `b` gives `a::b`). One lookup per goto, so plain
    /// `parent()` walks are fine here.
    pub fn path_segment_prefix(&self, file: FileId, byte: usize) -> Option<String> {
        let st = self.files.get(&file).filter(|s| s.lang == Lang::Rust)?;
        let node = st.tree.root_node().descendant_for_byte_range(byte, byte)?;
        if node.kind() != "identifier" {
            return None;
        }
        let parent = node.parent()?;
        let own = match parent.kind() {
            "scoped_identifier" | "scoped_type_identifier" => {
                if parent.child_by_field_name("name") == Some(node) {
                    st.rope.byte_slice(parent.byte_range()).to_string()
                } else {
                    st.rope.byte_slice(node.byte_range()).to_string()
                }
            }
            "use_wildcard" => st.rope.byte_slice(node.byte_range()).to_string(),
            _ => return None,
        };
        // a path that is not in a use item has no group around it
        match crate::rust_paths::group_prefix(node, &st.rope) {
            Some(group) => Some(format!("{group}::{own}")),
            None => Some(own),
        }
    }
}
