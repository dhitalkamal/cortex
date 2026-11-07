//! Same-named types in different modules pool their members under one
//! container name: just has `Interpreter<T>` in src and an unrelated
//! `Interpreter<'a>` in tests/json.rs, so `shell.command` reached both
//! `command` fields. The index side narrows its member uses the same way
//! (`narrow_to_visible_type`); this is the inferencer's half.

use super::Engine;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// `cands`, members of `ty` already cut down to the one name the use
    /// asks for, minus those of a same-named type the use at `byte` in
    /// `file` cannot see. Methods often sit in an impl in another file than
    /// the type, so a member is dropped only when its own file declares a
    /// rival `ty`, never just for living elsewhere. The cut runs after the
    /// name filter: when the visible `ty` lacks the member (the receiver is
    /// another module's `Config`), nothing is left and all are kept.
    pub(super) fn narrow_to_visible(
        &self,
        file: FileId,
        byte: usize,
        ty: &str,
        cands: Vec<Symbol>,
    ) -> Vec<Symbol> {
        let first = cands.first().map(|d| d.file);
        if cands.iter().all(|d| Some(d.file) == first) {
            return cands;
        }
        let seen = self.visible_type_files(file, byte, ty);
        if seen.is_empty() {
            return cands;
        }
        let rivals: Vec<FileId> = self
            .graph
            .symbols()
            .filter(|d| d.role == SymbolRole::Def && d.name == ty && is_type_kind(d.kind))
            .map(|d| d.file)
            .filter(|f| !seen.contains(f))
            .collect();
        if cands.iter().all(|d| rivals.contains(&d.file)) {
            return cands;
        }
        cands
            .into_iter()
            .filter(|d| !rivals.contains(&d.file))
            .collect()
    }

    /// The files declaring the `ty` a reference written at `byte` would
    /// resolve to, with the usual scope and import rules.
    fn visible_type_files(&self, file: FileId, byte: usize, ty: &str) -> Vec<FileId> {
        let probe = Symbol {
            name: ty.to_string(),
            role: SymbolRole::Ref,
            file,
            start_byte: byte,
            end_byte: byte,
            scope: None,
            kind: SymbolKind::TypeRef,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        };
        self.graph
            .resolve(&probe)
            .into_iter()
            .filter(|d| is_type_kind(d.kind))
            .map(|d| d.file)
            .collect()
    }
}

fn is_type_kind(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Struct | SymbolKind::Enum | SymbolKind::Class | SymbolKind::Interface
    )
}
