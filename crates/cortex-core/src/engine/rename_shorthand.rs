//! Rename support for TS/JS shorthand properties: `{ a }` in a pattern or an
//! object literal names both a property and a local, and renaming the local
//! must keep the property name: `{ a: new }`.

use super::Engine;
use crate::lang::Lang;
use crate::types::Symbol;

impl Engine {
    /// True when the occurrence's token is a shorthand property in TS/JS.
    pub(super) fn is_js_shorthand(&self, s: &Symbol) -> bool {
        let Some(f) = self.files.get(&s.file) else {
            return false;
        };
        if !matches!(f.lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
            return false;
        }
        f.tree
            .root_node()
            .descendant_for_byte_range(s.start_byte, s.end_byte)
            .is_some_and(|n| {
                matches!(
                    n.kind(),
                    "shorthand_property_identifier_pattern" | "shorthand_property_identifier"
                ) && n.byte_range() == (s.start_byte..s.end_byte)
            })
    }
}
