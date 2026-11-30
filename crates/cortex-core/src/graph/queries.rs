//! read queries over the graph: resolution, usages, importers, counts.

use std::collections::HashSet;

use super::Graph;
use crate::lang::Lang;
use crate::types::{Diagnostic, FileId, Symbol, SymbolKind, SymbolRole};

impl Graph {
    /// The definitions a reference resolves to. Nearest enclosing scoped
    /// definition wins (lexical shadowing); otherwise a module-level definition,
    /// preferring one in the reference's own file. Never crosses languages.
    pub fn resolve(&self, reference: &Symbol) -> Vec<Symbol> {
        crate::index::Index::new(self)
            .resolve(reference)
            .into_iter()
            .cloned()
            .collect()
    }

    /// The methods defined on a type (by container name), ordered by position.
    pub fn methods_of(&self, type_name: &str) -> Vec<Symbol> {
        let mut out: Vec<Symbol> = self
            .symbols()
            .filter(|s| s.role == SymbolRole::Def && s.container.as_deref() == Some(type_name))
            .cloned()
            .collect();
        out.sort_by(|a, b| a.file.cmp(&b.file).then(a.start_byte.cmp(&b.start_byte)));
        out
    }

    /// (file, local name) of the dynamic bindings that rename `def`'s name
    /// (`const { name: local } = await import(..)`).
    fn renamed_imports(&self, def: &Symbol) -> HashSet<(FileId, &str)> {
        // only js/ts dynamic bindings rename: skip the scan for other languages
        if !matches!(
            self.lang_of(def.file),
            Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
        ) {
            return HashSet::new();
        }
        self.symbols()
            .filter(|s| s.role == SymbolRole::Import && s.container.as_deref() == Some(&def.name))
            .map(|s| (s.file, s.name.as_str()))
            .collect()
    }

    /// Every import statement bringing in `name`, across files.
    pub fn imports_named(&self, name: &str) -> Vec<Symbol> {
        let mut out: Vec<Symbol> = self
            .symbols()
            .filter(|s| s.role == SymbolRole::Import && s.name == name)
            .cloned()
            .collect();
        // symbols iterate in hash order; callers take the first hit
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    /// An import is used if some reference in its file resolves cross-file
    /// through it, or to the import itself (an external module that binds
    /// locally).
    pub fn import_is_used(&self, import: &Symbol) -> bool {
        let index = crate::index::Index::new(self);
        self.symbols().any(|r| {
            r.role == SymbolRole::Ref
                && r.file == import.file
                && r.name == import.name
                && index.resolve(r).iter().any(|d| {
                    d.file != import.file
                        || (d.role == SymbolRole::Import && d.start_byte == import.start_byte)
                        // `use self::E::V` in E's own file, reached as the variant
                        || (d.kind == SymbolKind::Variant
                            && crate::index::imports_from_enum(import, d))
                })
        })
    }

    /// The references that resolve to a given definition: scope-aware
    /// find-usages.
    pub fn usages(&self, def: &Symbol) -> Vec<Symbol> {
        self.usages_in(&crate::index::Index::new(self), def)
    }

    /// `usages` with an index the caller already built, so one find-usages
    /// call builds it once instead of per part.
    pub fn usages_in(&self, index: &crate::index::Index, def: &Symbol) -> Vec<Symbol> {
        let is_def = |d: &&Symbol| d.file == def.file && d.start_byte == def.start_byte;
        let renames = self.renamed_imports(def);
        let mut out: Vec<Symbol> = self
            .symbols()
            .filter(|r| {
                r.name == def.name
                    || (!renames.is_empty() && renames.contains(&(r.file, r.name.as_str())))
            })
            .filter(|r| match r.role {
                SymbolRole::Ref => index.resolve(r).iter().any(is_def),
                // a member use whose receiver type pinned this method
                SymbolRole::MemberRef => index.member_targets(r).precise.iter().any(is_def),
                _ => false,
            })
            .cloned()
            .collect();
        // symbols iterate in hash order; fix the order so output is stable
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    /// Member uses (`x.name`) that may reach a method because the receiver's
    /// type is unknown. Kept out of `usages` so find-usages and rename stay
    /// exact; outline counts and unused-method detection add them back.
    pub fn possible_usages(&self, def: &Symbol) -> Vec<Symbol> {
        self.possible_usages_in(&crate::index::Index::new(self), def)
    }

    /// `possible_usages` with an index the caller already built, so one find-usages
    /// call builds it once instead of per part.
    pub fn possible_usages_in(&self, index: &crate::index::Index, def: &Symbol) -> Vec<Symbol> {
        let is_def = |d: &&Symbol| d.file == def.file && d.start_byte == def.start_byte;
        let mut out: Vec<Symbol> = self
            .symbols()
            .filter(|r| r.role == SymbolRole::MemberRef && r.name == def.name)
            .filter(|r| index.member_targets(r).possible.iter().any(is_def))
            .cloned()
            .collect();
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    /// Why a definition may have no visible uses yet is not dead (an
    /// attribute, decorator, hook or entry point), if anything does.
    pub fn reach_note(&self, def: &Symbol) -> Option<&'static str> {
        crate::inspect::reach_note(self, def)
    }

    /// Every way a definition is reached from the project: its code uses
    /// plus one per import line that brings it into another file. Matches
    /// what find_usages lists (usages, then `[import]` lines), so a name
    /// re-exported through `from .m import x as x` is not shown as unused,
    /// and an import beside calls counts once more, not instead of them.
    pub fn total_uses(&self, def: &Symbol) -> usize {
        self.use_count(def) + self.importers(def).len()
    }

    /// Exact plus possible uses of a definition.
    pub fn use_count(&self, def: &Symbol) -> usize {
        self.usages(def).len() + self.possible_usages(def).len()
    }

    /// The symbol (def or ref) whose span contains a byte offset in a file:
    /// what the cursor is "on".
    pub fn symbol_at(&self, file: FileId, byte: usize) -> Option<&Symbol> {
        // member uses are not what a cursor lookup should land on
        self.files
            .get(&file)?
            .iter()
            .find(|s| s.role != SymbolRole::MemberRef && s.contains(byte))
    }

    /// The definitions the member use under a cursor precisely reaches: the
    /// field behind `Config { glob: .. }`, narrowed the way find-usages is.
    /// Empty when there is no member use there or its receiver type is
    /// unknown (no guessing among same-named members).
    pub fn member_definitions(&self, file: FileId, byte: usize) -> Vec<Symbol> {
        let Some(m) = self
            .files
            .get(&file)
            .into_iter()
            .flatten()
            .find(|s| s.role == SymbolRole::MemberRef && s.contains(byte))
        else {
            return vec![];
        };
        let index = crate::index::Index::new(self);
        index
            .member_targets(m)
            .precise
            .into_iter()
            .cloned()
            .collect()
    }

    /// The imports (`use`, `pub use`, `from x import`) that bring `def` into
    /// another file.
    pub fn importers(&self, def: &Symbol) -> Vec<Symbol> {
        self.importers_in(&crate::index::Index::new(self), def)
    }

    /// `importers` with an index the caller already built, so one find-usages
    /// call builds it once instead of per part.
    pub fn importers_in(&self, index: &crate::index::Index, def: &Symbol) -> Vec<Symbol> {
        let mut out: Vec<Symbol> = self
            .symbols()
            .filter(|imp| imp.role == SymbolRole::Import && imported_name(imp) == def.name)
            .filter(|imp| {
                // resolve the imported name as a use in the importing file; the
                // resolver already follows the import (and rust re-exports)
                let as_use = Symbol {
                    role: SymbolRole::Ref,
                    module: None,
                    scope: None,
                    ..(*imp).clone()
                };
                index
                    .resolve(&as_use)
                    .iter()
                    .any(|d| d.file == def.file && d.start_byte == def.start_byte)
            })
            .cloned()
            .collect();
        // symbols iterate in hash order; fix the order so output is stable
        out.sort_by_key(|s| (s.file, s.start_byte));
        out
    }

    /// A trait's associated type or method: each impl's item of that name
    /// and the uses of that item. Navigation only; see `Index::impl_items`.
    pub fn impl_assoc_uses_in(&self, index: &crate::index::Index, def: &Symbol) -> Vec<Symbol> {
        let mut out = Vec::new();
        for item in index.impl_items(def) {
            out.push(item.clone());
            out.extend(self.usages_in(index, item));
        }
        out
    }

    pub fn symbol_count(&self) -> usize {
        self.files.values().map(Vec::len).sum()
    }

    /// On-the-fly analysis: unresolved references, unused definitions/imports,
    /// duplicate definitions, and shadowed imports. See `inspect`.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        crate::inspect::diagnostics(self)
    }
}

/// the name an import brings in from its module: the exported name behind a
/// renamed dynamic binding, else the local one
pub(crate) fn imported_name(imp: &Symbol) -> &str {
    imp.container.as_deref().unwrap_or(&imp.name)
}
