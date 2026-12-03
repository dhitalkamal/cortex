use std::collections::{BTreeMap, HashMap};

use crate::lang::Lang;
use crate::pkg_exports::Packages;
use crate::test_globals::TestEnvs;
use crate::tsconfig::PathAliases;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

mod bulk;
mod queries;
pub(crate) use queries::imported_name;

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
    /// js/ts: the local name each file exports as its default
    default_exports: HashMap<FileId, String>,
    /// rust: crates each file brings in under its own name, as (alias,
    /// crate); see `crate_alias`
    crate_aliases: HashMap<FileId, Vec<(String, String)>>,
    /// rust: each file's impl and trait blocks; see `rust_blocks`
    rust_blocks: HashMap<FileId, Vec<crate::rust_blocks::RustBlock>>,
    /// rust: each file's fn return types; see `rust_returns`
    rust_returns: HashMap<FileId, Vec<crate::rust_returns::RustReturn>>,
    /// python: each file's classes with their bases and annotated attributes
    py_classes: HashMap<FileId, Vec<crate::python_classes::PyClass>>,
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

    /// Record the name a js/ts file exports as its default.
    pub fn set_file_default_export(&mut self, file: FileId, name: Option<String>) {
        match name {
            Some(n) => self.default_exports.insert(file, n),
            None => self.default_exports.remove(&file),
        };
    }

    /// The local name a js/ts file exports as its default, if it names one.
    pub(crate) fn default_export_of(&self, file: FileId) -> Option<&str> {
        self.default_exports.get(&file).map(String::as_str)
    }

    /// Record a rust file's impl and trait blocks.
    pub(crate) fn set_file_rust_blocks(
        &mut self,
        file: FileId,
        blocks: Vec<crate::rust_blocks::RustBlock>,
    ) {
        if blocks.is_empty() {
            self.rust_blocks.remove(&file);
        } else {
            self.rust_blocks.insert(file, blocks);
        }
    }

    /// A rust file's impl and trait blocks, ordered by start.
    pub(crate) fn rust_blocks_of(&self, file: FileId) -> &[crate::rust_blocks::RustBlock] {
        self.rust_blocks
            .get(&file)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Record a rust file's fn return types.
    #[allow(dead_code)]
    pub(crate) fn set_file_rust_returns(
        &mut self,
        file: FileId,
        returns: Vec<crate::rust_returns::RustReturn>,
    ) {
        if returns.is_empty() {
            self.rust_returns.remove(&file);
        } else {
            self.rust_returns.insert(file, returns);
        }
    }

    /// A rust file's fn return types, in document order.
    #[allow(dead_code)]
    pub(crate) fn rust_returns_of(&self, file: FileId) -> &[crate::rust_returns::RustReturn] {
        self.rust_returns
            .get(&file)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Every file's fn return types, ordered by file id.
    #[allow(dead_code)]
    pub(crate) fn rust_returns_all(
        &self,
    ) -> impl Iterator<Item = (FileId, &[crate::rust_returns::RustReturn])> {
        let mut ids: Vec<FileId> = self.rust_returns.keys().copied().collect();
        ids.sort_unstable();
        ids.into_iter()
            .map(|id| (id, self.rust_returns[&id].as_slice()))
    }

    /// Record a python file's classes.
    pub(crate) fn set_file_py_classes(
        &mut self,
        file: FileId,
        classes: Vec<crate::python_classes::PyClass>,
    ) {
        if classes.is_empty() {
            self.py_classes.remove(&file);
        } else {
            self.py_classes.insert(file, classes);
        }
    }

    /// A python file's classes, ordered by position.
    pub(crate) fn py_classes_of(&self, file: FileId) -> &[crate::python_classes::PyClass] {
        self.py_classes.get(&file).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Every python file's classes, in file order.
    pub(crate) fn py_classes(
        &self,
    ) -> impl Iterator<Item = (FileId, &crate::python_classes::PyClass)> {
        let mut files: Vec<_> = self.py_classes.keys().copied().collect();
        files.sort_unstable();
        files
            .into_iter()
            .flat_map(move |f| self.py_classes[&f].iter().map(move |c| (f, c)))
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

    /// Whether a file is a pytest `conftest.py`, the only file whose fixtures
    /// reach other files.
    pub(crate) fn is_conftest_file(&self, file: FileId) -> bool {
        self.raw_paths
            .get(&file)
            .is_some_and(|p| p.rsplit('/').next() == Some("conftest.py"))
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

    /// Store a tsconfig (or similarly named config) without building rules;
    /// call `finalize_ts_aliases` once everything is loaded.
    pub fn add_ts_config(&mut self, dir: &str, file_name: &str, text: &str) {
        self.ts_aliases.add_config(dir, file_name, text);
    }

    /// Build the alias rules from the stored configs, following `extends`
    /// (workspace packages included).
    pub fn finalize_ts_aliases(&mut self) {
        let packages = &self.packages;
        self.ts_aliases
            .finalize(&|name| packages.dir_of_name(name).map(str::to_string));
    }

    /// Register a package.json (its directory and text) so test-runner
    /// globals resolve in that package's test files.
    pub fn add_package_json(&mut self, dir: &str, text: &str) {
        self.test_envs.add_package_json(dir, text);
        self.packages.add_package_json(dir, text);
    }

    /// Register a vitest/jest config file so its runner's globals resolve in
    /// the test files below `dir`.
    pub fn add_runner_config(&mut self, dir: &str, file_name: &str) {
        self.test_envs.add_runner_config(dir, file_name);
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

    /// The member uses (`x.name`) in one file.
    pub fn member_refs_in(&self, file: FileId) -> Vec<Symbol> {
        self.symbols_of(file)
            .filter(|s| s.role == SymbolRole::MemberRef)
            .cloned()
            .collect()
    }

    /// Every import across all files, ordered by file then position.
    pub fn imports(&self) -> Vec<Symbol> {
        self.collect_role(SymbolRole::Import)
    }

    /// Every reference across all files.
    pub fn references(&self) -> Vec<Symbol> {
        self.collect_role(SymbolRole::Ref)
    }
}
