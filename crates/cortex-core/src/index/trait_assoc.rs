//! rust associated types across a trait and its impls: `Self::Rejection` in
//! an impl is that impl's own `type Rejection = ..`, and a trait's
//! `type Rejection;` is used by every impl of that trait.

use super::Index;
use crate::lang::Lang;
use crate::rust_blocks::RustBlock;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl<'g> Index<'g> {
    /// Associated types reached through a type (`Self::Rejection`, written
    /// in an impl of a type that implements two traits with a `Rejection`):
    /// the ones in the reference's own impl block, when it holds any.
    pub(super) fn keep_own_impl(
        &self,
        reference: &Symbol,
        defs: Vec<&'g Symbol>,
    ) -> Vec<&'g Symbol> {
        if defs.len() < 2 || !defs.iter().all(|d| d.kind == SymbolKind::TypeAlias) {
            return defs;
        }
        let Some(block) = innermost(
            self.graph.rust_blocks_of(reference.file),
            reference.start_byte,
        ) else {
            return defs;
        };
        let own: Vec<&Symbol> = defs
            .iter()
            .copied()
            .filter(|d| d.file == reference.file && inside(block, d.start_byte))
            .collect();
        if own.is_empty() {
            defs
        } else {
            own
        }
    }

    /// For a trait's associated type: each impl's `type X = ..` and the uses
    /// of it in that impl. Navigation only, so the caller lists them apart
    /// from usages and nothing else counts them.
    pub fn impl_assoc_uses(&self, def: &Symbol) -> Vec<&'g Symbol> {
        let g = self.graph;
        if def.kind != SymbolKind::TypeAlias || g.lang_of(def.file) != Some(Lang::Rust) {
            return vec![];
        }
        let Some(trait_name) = def.container.as_deref() else {
            return vec![];
        };
        // the def must sit in that trait's own block
        let Some(trait_at) = g
            .rust_blocks_of(def.file)
            .iter()
            .filter(|b| b.is_trait && inside(b, def.start_byte))
            .find_map(|b| b.trait_name.as_ref().filter(|(n, _)| n == trait_name))
            .map(|(_, at)| *at)
        else {
            return vec![];
        };
        let is_the_trait = |d: &Symbol| d.file == def.file && d.start_byte == trait_at;
        let mut out = Vec::new();
        for (file, _) in g.modules() {
            let file = *file;
            let blocks = g.rust_blocks_of(file);
            if blocks.is_empty() || !g.symbols_of(file).any(|s| s.name == def.name) {
                continue;
            }
            for b in blocks.iter().filter(|b| !b.is_trait) {
                let Some((name, at)) = &b.trait_name else {
                    continue;
                };
                if name != trait_name || !self.trait_ref_is(file, *at, &is_the_trait) {
                    continue;
                }
                out.extend(self.uses_in_block(file, b, &def.name));
            }
        }
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    /// Whether the trait name written at `at` resolves to the trait.
    fn trait_ref_is(
        &self,
        file: FileId,
        at: usize,
        is_the_trait: &dyn Fn(&Symbol) -> bool,
    ) -> bool {
        self.graph
            .symbols_of(file)
            .find(|s| s.role == SymbolRole::Ref && s.start_byte == at)
            .is_some_and(|r| self.resolve(r).iter().any(|d| is_the_trait(d)))
    }

    /// The impl's `type name = ..` and the references inside the block that
    /// resolve to it.
    fn uses_in_block(&self, file: FileId, b: &RustBlock, name: &str) -> Vec<&'g Symbol> {
        let in_block = |s: &&Symbol| s.name == name && inside(b, s.start_byte);
        let Some(item) = self
            .graph
            .symbols_of(file)
            .filter(in_block)
            .find(|s| s.role == SymbolRole::Def && s.kind == SymbolKind::TypeAlias)
        else {
            return vec![];
        };
        let mut out = vec![item];
        out.extend(
            self.graph
                .symbols_of(file)
                .filter(in_block)
                .filter(|s| s.role == SymbolRole::Ref)
                .filter(|r| {
                    self.resolve(r)
                        .iter()
                        .any(|d| d.file == file && d.start_byte == item.start_byte)
                }),
        );
        out
    }
}

fn inside(b: &RustBlock, byte: usize) -> bool {
    b.lo <= byte && byte < b.hi
}

/// The smallest impl block around a byte (traits do not count: `Self::X`
/// there names the trait's own declaration).
fn innermost(blocks: &[RustBlock], byte: usize) -> Option<&RustBlock> {
    blocks
        .iter()
        .filter(|b| !b.is_trait && inside(b, byte))
        .min_by_key(|b| b.hi - b.lo)
}
