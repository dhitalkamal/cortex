//! The declared return type of a called function, when it is a primitive:
//! navigation inference skips primitives, so `helper(1) + helper(2)` or
//! `c.level()` would otherwise have no known type to return.

use super::Engine;
use crate::index::Index;
use crate::types::{FileId, SymbolKind};
use tree_sitter::Node;

impl Engine {
    /// The written return type of the function or method that the call node
    /// `call` invokes, only when it is a primitive (never generic, never
    /// `Self`). `None` for everything else.
    pub(super) fn call_return_primitive(&self, file: FileId, call: Node) -> Option<String> {
        let callee = match call.kind() {
            "call_expression" | "call" => call.child_by_field_name("function")?,
            "method_call_expression" => call.child_by_field_name("name")?,
            _ => return None,
        };
        let defs = match callee.kind() {
            "identifier" => {
                let r = self.graph.symbol_at(file, callee.start_byte())?;
                Index::new(&self.graph)
                    .resolve(r)
                    .into_iter()
                    .cloned()
                    .collect()
            }
            "field_identifier" => self.resolve_method_call(file, callee.start_byte()),
            // x.m(): the member name is the last child
            _ => {
                let name = callee
                    .child_by_field_name("property")
                    .or_else(|| callee.child_by_field_name("field"))?;
                self.resolve_method_call(file, name.start_byte())
            }
        };
        let [def] = defs.as_slice() else {
            return None;
        };
        if !matches!(def.kind, SymbolKind::Function | SymbolKind::Method) {
            return None;
        }
        let state = self.files.get(&def.file)?;
        let mut node = state
            .tree
            .root_node()
            .descendant_for_byte_range(def.start_byte, def.start_byte);
        while let Some(n) = node {
            if let Some(ret) = n
                .child_by_field_name("return_type")
                .or_else(|| n.child_by_field_name("result"))
            {
                let text = state.rope.byte_slice(ret.byte_range()).to_string();
                let text = text.trim_start_matches(':').trim().to_string();
                return is_primitive(&text).then_some(text);
            }
            if n.kind().contains("function") || n.kind().contains("method") {
                return None;
            }
            node = n.parent();
        }
        None
    }
}

fn is_primitive(t: &str) -> bool {
    matches!(
        t,
        "u8" | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "f32"
            | "f64"
            | "bool"
            | "String"
            | "int"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "uint"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "float32"
            | "float64"
            | "string"
            | "number"
            | "boolean"
    )
}
