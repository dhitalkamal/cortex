use std::collections::{HashMap, HashSet};

use crate::lang::Lang;
use crate::types::{Diagnostic, FileId, Symbol, SymbolKind, SymbolRole};

/// The semantic graph. Symbols are stored per file so an edit replaces exactly
/// one file's slice — the incremental-update primitive. Resolution is
/// language-aware with same-file shadowing; block scopes and imports are a
/// later layer.
#[derive(Default)]
pub struct Graph {
    files: HashMap<FileId, Vec<Symbol>>,
    langs: HashMap<FileId, Lang>,
    modules: HashMap<FileId, Vec<String>>,
    dirs: HashMap<FileId, Vec<String>>,
    /// True once a whole project has been loaded (not just hand-opened files).
    /// Top-level unused-detection is only sound in this closed-world mode.
    whole_program: bool,
}

impl Graph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace one file's symbols. This is what an incremental reparse feeds in.
    pub fn set_file(&mut self, file: FileId, symbols: Vec<Symbol>) {
        self.files.insert(file, symbols);
    }

    /// Remove and return one file's symbols, for in-place incremental rebuild.
    pub fn take_file(&mut self, file: FileId) -> Vec<Symbol> {
        self.files.remove(&file).unwrap_or_default()
    }

    /// Record a file's language, so resolution never crosses language
    /// boundaries.
    pub fn set_file_lang(&mut self, file: FileId, lang: Lang) {
        self.langs.insert(file, lang);
    }

    pub(crate) fn lang_of(&self, file: FileId) -> Option<Lang> {
        self.langs.get(&file).copied()
    }

    /// Record a file's module path (`src/foo.rs` -> `["foo"]`), for path-aware
    /// import resolution.
    pub fn set_file_module(&mut self, file: FileId, module: Vec<String>) {
        self.modules.insert(file, module);
    }

    fn module_of(&self, file: FileId) -> &[String] {
        self.modules.get(&file).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Record a file's directory module (`pkg/foo.py` -> `["pkg"]`), the base
    /// for Python/TS relative imports.
    pub fn set_file_dir(&mut self, file: FileId, dir: Vec<String>) {
        self.dirs.insert(file, dir);
    }

    fn dir_of(&self, file: FileId) -> &[String] {
        self.dirs.get(&file).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Record that the graph now holds a whole program (a closed world), which
    /// makes top-level unused-detection sound.
    pub fn set_whole_program(&mut self, yes: bool) {
        self.whole_program = yes;
    }

    pub(crate) fn is_whole_program(&self) -> bool {
        self.whole_program
    }

    pub(crate) fn symbols(&self) -> impl Iterator<Item = &Symbol> {
        self.files.values().flatten()
    }

    fn collect_role(&self, role: SymbolRole) -> Vec<Symbol> {
        let mut out: Vec<Symbol> = self.symbols().filter(|s| s.role == role).cloned().collect();
        out.sort_by(|a, b| a.file.cmp(&b.file).then(a.start_byte.cmp(&b.start_byte)));
        out
    }

    /// Every definition across all files, ordered by file then position — the
    /// backing data for a structure/outline view.
    pub fn definitions(&self) -> Vec<Symbol> {
        // local bindings (parameters) resolve references but are not outline items
        self.collect_role(SymbolRole::Def)
            .into_iter()
            .filter(|d| d.kind != SymbolKind::Binding)
            .collect()
    }

    /// Every reference across all files.
    pub fn references(&self) -> Vec<Symbol> {
        self.collect_role(SymbolRole::Ref)
    }

    /// The definitions a reference resolves to. Nearest enclosing scoped
    /// definition wins (lexical shadowing); otherwise a module-level definition,
    /// preferring one in the reference's own file. Never crosses languages.
    pub fn resolve(&self, reference: &Symbol) -> Vec<Symbol> {
        let lang = self.lang_of(reference.file);
        let candidates: Vec<&Symbol> = self
            .symbols()
            .filter(|s| {
                s.role == SymbolRole::Def
                    && s.name == reference.name
                    && same_family(self.lang_of(s.file), lang)
            })
            .collect();

        // A scoped definition in the same file whose range covers the reference
        // shadows everything outer; the innermost (smallest) one wins.
        let innermost = candidates
            .iter()
            .copied()
            .filter(|d| d.file == reference.file)
            .filter_map(|d| d.scope.map(|(lo, hi)| (d, lo, hi)))
            .filter(|(_, lo, hi)| reference.start_byte >= *lo && reference.start_byte < *hi)
            .min_by_key(|(_, lo, hi)| hi - lo);
        if let Some((def, _, _)) = innermost {
            return vec![def.clone()];
        }

        // A module-level definition in the reference's own file wins next.
        let local: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| d.scope.is_none() && d.file == reference.file)
            .collect();
        if !local.is_empty() {
            return local.into_iter().cloned().collect();
        }

        // Cross-file only if the referencing file imports the name. A qualified
        // import is resolved through the module tree: its prefix names a target
        // module, and a file whose module path matches wins. When no open file
        // matches the target (e.g. `crate::x` with no crate-root file present),
        // resolution falls back to any same-language file — the permissive
        // behavior that holds for a flat, structure-less set of files.
        let imports: Vec<&Symbol> = self
            .files
            .get(&reference.file)
            .map(|syms| {
                syms.iter()
                    .filter(|s| s.role == SymbolRole::Import && s.name == reference.name)
                    .collect()
            })
            .unwrap_or_default();
        if imports.is_empty() {
            return vec![];
        }
        let current = self.module_of(reference.file);
        let current_dir = self.dir_of(reference.file);
        let targets: Vec<Vec<String>> = imports
            .iter()
            .filter_map(|imp| imp.module.as_deref())
            .filter_map(|prefix| {
                lang.and_then(|l| crate::module::resolve_import(current, current_dir, prefix, l))
            })
            .collect();
        // a target file matches by module path. cross-language files may share a
        // path, but they are never among `candidates` (which is language-filtered)
        // and file ids are unique, so they only ever act as a harmless allowlist
        // entry; resolution itself never crosses languages.
        let target_files: HashSet<FileId> = self
            .modules
            .iter()
            .filter(|(_, mp)| targets.iter().any(|t| t == *mp))
            .map(|(f, _)| *f)
            .collect();
        let precise = !target_files.is_empty();
        let found: Vec<Symbol> = candidates
            .into_iter()
            .filter(|d| {
                d.scope.is_none()
                    && d.file != reference.file
                    && (!precise || target_files.contains(&d.file))
            })
            .cloned()
            .collect();
        // an import of an external module still binds its name: with no project
        // definition behind it, the reference resolves to the import itself.
        if found.is_empty() && lang.is_some_and(|l| l.imports_bind_locally()) {
            return imports.into_iter().cloned().collect();
        }
        found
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

    /// Every import statement bringing in `name`, across files.
    pub fn imports_named(&self, name: &str) -> Vec<Symbol> {
        self.symbols()
            .filter(|s| s.role == SymbolRole::Import && s.name == name)
            .cloned()
            .collect()
    }

    /// Whether a qualified import names a module that is one of the loaded
    /// files. False for an external module (stdlib, installed package), whose
    /// names cannot be checked for use.
    pub fn import_targets_project(&self, import: &Symbol) -> bool {
        let lang = self.lang_of(import.file);
        let target = import.module.as_deref().and_then(|prefix| {
            lang.and_then(|l| {
                crate::module::resolve_import(
                    self.module_of(import.file),
                    self.dir_of(import.file),
                    prefix,
                    l,
                )
            })
        });
        target.is_some_and(|t| self.modules.values().any(|mp| *mp == t))
    }

    /// An import is used if some reference in its file resolves cross-file
    /// through it, or to the import itself (an external module that binds
    /// locally).
    pub fn import_is_used(&self, import: &Symbol) -> bool {
        self.symbols().any(|r| {
            r.role == SymbolRole::Ref
                && r.file == import.file
                && r.name == import.name
                && self.resolve(r).iter().any(|d| {
                    d.file != import.file
                        || (d.role == SymbolRole::Import && d.start_byte == import.start_byte)
                })
        })
    }

    /// The references that resolve to a given definition — scope-aware
    /// find-usages.
    pub fn usages(&self, def: &Symbol) -> Vec<Symbol> {
        self.symbols()
            .filter(|r| r.role == SymbolRole::Ref && r.name == def.name)
            .filter(|r| {
                self.resolve(r)
                    .iter()
                    .any(|d| d.file == def.file && d.start_byte == def.start_byte)
            })
            .cloned()
            .collect()
    }

    /// The symbol (def or ref) whose span contains a byte offset in a file —
    /// what the cursor is "on".
    pub fn symbol_at(&self, file: FileId, byte: usize) -> Option<&Symbol> {
        self.files.get(&file)?.iter().find(|s| s.contains(byte))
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

// two files resolve against each other when both languages are known and in
// the same family (see Lang::same_family).
fn same_family(a: Option<Lang>, b: Option<Lang>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same_family(b),
        (None, None) => true,
        _ => false,
    }
}
