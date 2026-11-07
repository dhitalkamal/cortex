//! rust trait items across a trait and its impls: `Self::Rejection` in an
//! impl is that impl's own `type Rejection = ..`, a trait's `type Rejection;`
//! or `fn f` is used by every impl of that trait, and a method called on a fn
//! item is a blanket impl's.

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

    /// For a trait's associated type or method: the item of that name in
    /// each impl of the trait (`type X = ..`, `fn x`). The caller lists them
    /// and their uses apart from usages: navigation only.
    pub fn impl_items(&self, def: &Symbol) -> Vec<&'g Symbol> {
        let g = self.graph;
        let wanted = |k: SymbolKind| match def.kind {
            SymbolKind::TypeAlias => k == SymbolKind::TypeAlias,
            SymbolKind::Function | SymbolKind::Method => {
                matches!(k, SymbolKind::Function | SymbolKind::Method)
            }
            _ => false,
        };
        if !wanted(def.kind) || g.lang_of(def.file) != Some(Lang::Rust) {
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
                out.extend(g.symbols_of(file).find(|s| {
                    s.role == SymbolRole::Def
                        && s.name == def.name
                        && wanted(s.kind)
                        && inside(b, s.start_byte)
                }));
            }
        }
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    /// `handler.f()` where `handler` is a fn item: a fn has no methods of its
    /// own, so `f` is a blanket impl's (`impl<H: Handler> Ext for H`).
    pub(super) fn fn_item_members(&self, m: &Symbol) -> Vec<&'g Symbol> {
        let Some(recv) = m
            .module
            .as_deref()
            .and_then(|x| x.strip_prefix(crate::member_refs::RECV_PREFIX))
        else {
            return vec![];
        };
        let probe = Symbol {
            name: recv.to_string(),
            role: SymbolRole::Ref,
            file: m.file,
            start_byte: m.start_byte,
            end_byte: m.start_byte,
            scope: None,
            kind: SymbolKind::Reference,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        };
        let targets = self.resolve(&probe);
        let fn_item = !targets.is_empty()
            && targets
                .iter()
                .all(|d| d.kind == SymbolKind::Function && d.container.is_none());
        if !fn_item {
            return vec![];
        }
        self.defs
            .get(&(Some(Lang::Rust), m.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|d| d.container.is_some())
            .filter(|d| {
                self.graph
                    .rust_blocks_of(d.file)
                    .iter()
                    .any(|b| b.blanket && inside(b, d.start_byte))
            })
            .collect()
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

/// Rust method lookup tries a type's inherent items before its trait
/// items: with `impl W { fn go }` and `impl Tr for W { fn go }`, both
/// `w.go()` and `W::go()` call the inherent one (fd's `DirEntry::file_type`,
/// tower's `ServiceBuilder::layer`). Drops the trait impl members when an
/// inherent function of the name is among `defs`. Rust also picks by
/// receiver form first (a by-value trait method can beat an `&self`
/// inherent one); that rare case is not modeled.
pub(crate) fn inherent_first<S: std::borrow::Borrow<Symbol>>(defs: Vec<S>) -> Vec<S> {
    // the containers holding an inherent fn of the name; a trait's own
    // declaration has the trait as container, so it never shadows an impl
    let inherent: Vec<&str> = defs
        .iter()
        .map(|d| d.borrow())
        .filter(|d| is_impl_member(d) && !d.trait_impl)
        .filter_map(|d| d.container.as_deref())
        .collect();
    let shadowed = |d: &Symbol| {
        d.trait_impl
            && d.container
                .as_deref()
                .is_some_and(|c| inherent.contains(&c))
    };
    if !defs.iter().any(|d| shadowed(d.borrow())) {
        return defs;
    }
    let keep: Vec<bool> = defs.iter().map(|d| !shadowed(d.borrow())).collect();
    defs.into_iter()
        .zip(keep)
        .filter_map(|(d, k)| k.then_some(d))
        .collect()
}

/// A rust impl or trait member: callable only through a receiver or a type
/// path, never by bare name. A fn nested in a method body has the impl's
/// type as container too, but also a scope, and is called bare.
pub(crate) fn is_impl_member(d: &Symbol) -> bool {
    matches!(d.kind, SymbolKind::Method | SymbolKind::Function)
        && d.container.is_some()
        && d.scope.is_none()
}
