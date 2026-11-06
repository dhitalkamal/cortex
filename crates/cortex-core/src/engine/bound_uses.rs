//! Calls through a generic bound or on a tuple are member uses with no known
//! receiver type at load time. For a trait's method (or a tuple impl's) the
//! inferencer can type them at find-usages time, the same way goto does.

use tree_sitter::Node;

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
        if self.graph.lang_of(def.file) != Some(Lang::Rust) {
            return (vec![], possible);
        }
        let trait_name = self.graph.rust_blocks_of(def.file).iter().find_map(|b| {
            let inside = b.lo <= def.start_byte && def.start_byte < b.hi;
            if !inside {
                return None;
            }
            b.trait_name.as_ref().map(|(name, _)| name.clone())
        });
        let Some(trait_name) = trait_name else {
            return (vec![], possible);
        };
        possible.into_iter().partition(|u| {
            // inference costs milliseconds and a trait method like
            // `into_response` has hundreds of possible uses: only infer the
            // ones a bound or a tuple could type
            self.could_be_bound_use(u, &trait_name)
                && self
                    .resolve_method_call(u.file, u.start_byte)
                    .iter()
                    .any(|d| d.file == def.file && d.start_byte == def.start_byte)
        })
    }

    /// Whether a use sits under generics that name the trait in a bound, or
    /// inside an impl for a tuple, or is called on a tuple. Text checks on the
    /// enclosing headers only, so cheap.
    fn could_be_bound_use(&self, u: &Symbol, trait_name: &str) -> bool {
        let Some(st) = self.files.get(&u.file) else {
            return false;
        };
        let Some(node) = st
            .tree
            .root_node()
            .descendant_for_byte_range(u.start_byte, u.start_byte)
        else {
            return false;
        };
        let names_trait = |n: Node| {
            st.rope
                .byte_slice(n.byte_range())
                .to_string()
                .contains(trait_name)
        };
        let mut cur = node.parent();
        while let Some(p) = cur {
            match p.kind() {
                "field_expression" | "call_expression" => {
                    let recv = p
                        .child_by_field_name("value")
                        .or_else(|| p.child_by_field_name("function"));
                    if recv.is_some_and(|r| r.kind() == "tuple_expression") {
                        return true;
                    }
                }
                "function_item" | "impl_item" | "trait_item" => {
                    if p.kind() == "impl_item"
                        && p.child_by_field_name("type")
                            .is_some_and(|t| t.kind() == "tuple_type")
                    {
                        return true;
                    }
                    let bounded = p
                        .child_by_field_name("type_parameters")
                        .is_some_and(names_trait)
                        || p.named_children(&mut p.walk())
                            .any(|c| c.kind() == "where_clause" && names_trait(c));
                    if bounded {
                        return true;
                    }
                }
                _ => {}
            }
            cur = p.parent();
        }
        false
    }
}
