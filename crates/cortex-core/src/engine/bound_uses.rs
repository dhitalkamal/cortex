//! Calls through a generic bound or on a tuple are member uses with no known
//! receiver type at load time. For a trait's method (or a tuple impl's) the
//! inferencer can type them at find-usages time, the same way goto does.

use super::Engine;
use crate::lang::Lang;
use crate::types::Symbol;

impl Engine {
    /// Split a method's possible uses into the ones goto resolves to this
    /// method (exact) and the rest. Only for a rust method declared in a trait
    /// or in a trait impl; any other def keeps all its possible uses.
    pub fn split_bound_uses(
        &self,
        def: &Symbol,
        possible: Vec<Symbol>,
    ) -> (Vec<Symbol>, Vec<Symbol>) {
        let in_trait_item = self.graph.lang_of(def.file) == Some(Lang::Rust)
            && self.graph.rust_blocks_of(def.file).iter().any(|b| {
                (b.is_trait || b.trait_name.is_some())
                    && b.lo <= def.start_byte
                    && def.start_byte < b.hi
            });
        if !in_trait_item {
            return (vec![], possible);
        }
        possible.into_iter().partition(|u| {
            self.resolve_method_call(u.file, u.start_byte)
                .iter()
                .any(|d| d.file == def.file && d.start_byte == def.start_byte)
        })
    }
}
