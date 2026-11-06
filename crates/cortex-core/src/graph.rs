use std::collections::{BTreeMap, HashMap};

use crate::lang::Lang;
use crate::pkg_exports::Packages;
use crate::test_globals::TestEnvs;
use crate::tsconfig::PathAliases;
use crate::types::{Diagnostic, FileId, Symbol, SymbolKind, SymbolRole};

/// The semantic graph. Symbols are stored per file so an edit replaces exactly
/// one file's slice — the incremental-update primitive. Resolution is
/// language-aware with same-file shadowing; block scopes and imports are a
/// later layer.
#[derive(Default)]
pub struct Graph {
    // ordered for the same reason as Engine::files: symbols() is walked by
    // callers that take the first hit
    files: BTreeMap<FileId, Vec<Symbol>>,
    langs: HashMap<FileId, Lang>,
    modules: HashMap<FileId, Vec<String>>,
    dirs: HashMap<FileId, Vec<String>>,
    raw_dirs: HashMap<FileId, String>,
    /// go: method names declared by each file's interface types
    go_ifaces: HashMap<FileId, Vec<String>>,
    /// rust: crates each file brings in under its own name, as (alias,
    /// crate); see `crate_alias`
    crate_aliases: HashMap<FileId, Vec<(String, String)>>,
    /// normalized file paths, for resolving rust `#[path = ".."]` targets
    raw_paths: HashMap<FileId, String>,
    /// True once a whole project has been loaded (not just hand-opened files).
    /// Top-level unused-detection is only sound in this closed-world mode.
    whole_program: bool,
    /// go.mod files as (raw dir, declared module path)
    go_mods: Vec<(String, String)>,
    /// rust crates from Cargo.toml files as (manifest dir, crate name); empty
    /// when no manifest was loaded, which keeps the crate-less behavior
    crates: Vec<(String, String)>,
    /// ts path aliases from tsconfig.json files
    ts_aliases: PathAliases,
    /// test runners declared by package.json files
    test_envs: TestEnvs,
    /// workspace packages (name and exports map) from package.json files
    packages: Packages,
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

    /// Record the method names a go file's interface types declare.
    pub fn set_file_ifaces(&mut self, file: FileId, names: Vec<String>) {
        if names.is_empty() {
            self.go_ifaces.remove(&file);
        } else {
            self.go_ifaces.insert(file, names);
        }
    }

    /// Record the crates a rust file re-exports under its own names.
    pub fn set_file_crate_aliases(&mut self, file: FileId, aliases: Vec<(String, String)>) {
        if aliases.is_empty() {
            self.crate_aliases.remove(&file);
        } else {
            self.crate_aliases.insert(file, aliases);
        }
    }

    pub(crate) fn crate_aliases(&self) -> impl Iterator<Item = (&FileId, &Vec<(String, String)>)> {
        self.crate_aliases.iter()
    }

    /// Whether any loaded go interface declares a method of this name.
    pub(crate) fn declares_iface_method(&self, name: &str) -> bool {
        self.go_ifaces.values().any(|v| v.iter().any(|n| n == name))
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

    pub(crate) fn module_of(&self, file: FileId) -> &[String] {
        self.modules.get(&file).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Record a file's directory module (`pkg/foo.py` -> `["pkg"]`), the base
    /// for Python/TS relative imports.
    pub fn set_file_dir(&mut self, file: FileId, dir: Vec<String>) {
        self.dirs.insert(file, dir);
    }

    pub(crate) fn dir_of(&self, file: FileId) -> &[String] {
        self.dirs.get(&file).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Record a file's raw parent directory (no `src/` stripping), the go
    /// package key: one directory is one package.
    pub fn set_file_raw_dir(&mut self, file: FileId, dir: String) {
        self.raw_dirs.insert(file, dir);
    }

    /// Record a file's normalized path (see `module::raw_path_key`).
    pub fn set_file_raw_path(&mut self, file: FileId, path: String) {
        self.raw_paths.insert(file, path);
    }

    /// Whether a file is an `index` module (js/ts barrel).
    pub(crate) fn is_index_file(&self, file: FileId) -> bool {
        self.raw_paths.get(&file).is_some_and(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            name.split('.').next() == Some("index")
        })
    }

    /// Every file's normalized path.
    pub(crate) fn raw_paths(&self) -> impl Iterator<Item = (&FileId, &String)> {
        self.raw_paths.iter()
    }

    pub(crate) fn raw_dir_of(&self, file: FileId) -> &str {
        self.raw_dirs.get(&file).map(String::as_str).unwrap_or("")
    }

    /// Record that the graph now holds a whole program (a closed world), which
    /// makes top-level unused-detection sound.
    pub fn set_whole_program(&mut self, yes: bool) {
        self.whole_program = yes;
    }

    /// Register a go.mod (its directory and text) so import paths under its
    /// module path map to packages in the loaded files.
    pub fn add_go_mod(&mut self, dir: &str, text: &str) {
        if let Some(module) = crate::module::go_mod_module(text) {
            self.go_mods
                .push((crate::module::raw_path_key(dir), module));
        }
    }

    /// Register a Cargo.toml (its directory and text): files under
    /// `<dir>/src/` belong to the crate it names.
    pub fn add_cargo_manifest(&mut self, dir: &str, text: &str) {
        if let Some(name) = crate::cargo::crate_name(text) {
            self.crates.push((crate::module::raw_path_key(dir), name));
        }
    }

    /// The crate a file belongs to: the deepest manifest whose `src/` holds
    /// it. Tests, examples and benches outside `src/` belong to none, so they
    /// keep the crate-less behavior (and reach libraries by crate name).
    pub(crate) fn crate_of(&self, file: FileId) -> Option<&str> {
        let path = self.raw_paths.get(&file)?;
        self.crates
            .iter()
            .filter(|(d, _)| {
                let src = if d.is_empty() {
                    "src/".to_string()
                } else {
                    format!("{d}/src/")
                };
                path.starts_with(&src)
            })
            .max_by_key(|(d, _)| d.len())
            .map(|(_, n)| n.as_str())
    }

    /// Whether `name` is a crate of this workspace.
    pub(crate) fn is_crate(&self, name: &str) -> bool {
        self.crates.iter().any(|(_, n)| n == name)
    }

    /// The go.mod owning a raw directory: the deepest one at or above it, so
    /// a nested module shadows its parent. Returns (go.mod dir, module path).
    pub(crate) fn go_mod_of(&self, raw_dir: &str) -> Option<(&str, &str)> {
        self.go_mods
            .iter()
            .filter(|(d, _)| {
                d.is_empty()
                    || raw_dir == d
                    || raw_dir
                        .strip_prefix(d.as_str())
                        .is_some_and(|r| r.starts_with('/'))
            })
            .max_by_key(|(d, _)| d.len())
            .map(|(d, m)| (d.as_str(), m.as_str()))
    }

    /// Register a tsconfig.json (its directory and text) so `@/` style path
    /// aliases resolve to project files.
    pub fn add_tsconfig(&mut self, dir: &str, text: &str) {
        self.ts_aliases.add_tsconfig(dir, text);
    }

    /// Register a package.json (its directory and text) so test-runner
    /// globals resolve in that package's test files.
    pub fn add_package_json(&mut self, dir: &str, text: &str) {
        self.test_envs.add_package_json(dir, text);
        self.packages.add_package_json(dir, text);
    }

    pub(crate) fn packages(&self) -> &Packages {
        &self.packages
    }

    /// Whether `name` is a test-runner global in `file` (see test_globals).
    pub(crate) fn is_test_global(&self, file: FileId, name: &str) -> bool {
        self.raw_paths
            .get(&file)
            .is_some_and(|p| self.test_envs.is_test_global(p, name))
    }

    pub(crate) fn ts_aliases(&self) -> &PathAliases {
        &self.ts_aliases
    }

    pub(crate) fn is_whole_program(&self) -> bool {
        self.whole_program
    }

    pub(crate) fn modules(&self) -> impl Iterator<Item = (&FileId, &Vec<String>)> {
        self.modules.iter()
    }

    /// The symbols of one file.
    pub(crate) fn symbols_of(&self, file: FileId) -> impl Iterator<Item = &Symbol> {
        self.files.get(&file).into_iter().flatten()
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

    /// The references that resolve to a given definition — scope-aware
    /// find-usages.
    pub fn usages(&self, def: &Symbol) -> Vec<Symbol> {
        self.usages_in(&crate::index::Index::new(self), def)
    }

    /// `usages` with an index the caller already built, so one find-usages
    /// call builds it once instead of per part.
    pub fn usages_in(&self, index: &crate::index::Index, def: &Symbol) -> Vec<Symbol> {
        let is_def = |d: &&Symbol| d.file == def.file && d.start_byte == def.start_byte;
        let mut out: Vec<Symbol> = self
            .symbols()
            .filter(|r| r.name == def.name)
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

    /// The symbol (def or ref) whose span contains a byte offset in a file —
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
            .filter(|imp| imp.role == SymbolRole::Import && imp.name == def.name)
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

    pub fn symbol_count(&self) -> usize {
        self.files.values().map(Vec::len).sum()
    }

    /// On-the-fly analysis: unresolved references, unused definitions/imports,
    /// duplicate definitions, and shadowed imports. See `inspect`.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        crate::inspect::diagnostics(self)
    }
}
