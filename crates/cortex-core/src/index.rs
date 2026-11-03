//! Lookup index over a graph snapshot. Built once per call (or once per bulk
//! pass), it makes reference resolution cost proportional to the number of
//! same-named candidates instead of the whole symbol table. `Graph::resolve`
//! delegates here so there is a single resolution implementation.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use self::fxmap::{FastMap, FastSet};

use crate::graph::Graph;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

mod resolve_all;
mod rust_local;
mod rust_module_uses;
mod fxmap;
mod members;
mod rust_mods;
mod rust_qualified;
mod ts_modules;

/// Borrowed lookup tables over one graph. Candidate lists keep the graph's
/// symbol iteration order, so results match a plain scan exactly.
pub struct Index<'g> {
    graph: &'g Graph,
    /// definitions by (language of their file, name)
    defs: FastMap<(Option<Lang>, &'g str), Vec<&'g Symbol>>,
    /// definitions by (file, name): the same-file shadowing checks look here,
    /// so a common local name does not scan every file's bindings
    file_defs: FastMap<(FileId, &'g str), Vec<&'g Symbol>>,
    /// imports by (file, bound name)
    imports: FastMap<(FileId, &'g str), Vec<&'g Symbol>>,
    /// files by module path
    modules: HashMap<Vec<String>, Vec<FileId>>,
    /// module paths set by rust `#[path]` mod declarations, over the file path
    module_overrides: HashMap<FileId, Vec<String>>,
    /// memo tables for lookups every reference in a file repeats (an import
    /// specifier's target module, the files a barrel forwards)
    memo: Memo<'g>,
}

/// A memo keyed by file, then by name or import specifier.
type PerFile<V> = HashMap<FileId, HashMap<String, V>>;

/// Per-index caches, filled on first use. Results never depend on anything
/// but the immutable graph, so a hit equals a recompute.
#[derive(Default)]
struct Memo<'g> {
    /// (file, import specifier) -> target module path
    target_module: RefCell<PerFile<Option<Vec<String>>>>,
    /// (file, import specifier) -> loaded files the specifier names
    module_files: RefCell<PerFile<Rc<HashSet<FileId>>>>,
    /// sorted start files -> files their `export *` edges reach
    star_reach: RefCell<HashMap<Vec<FileId>, Rc<HashSet<FileId>>>>,
    /// (file, imported name) -> what the name resolves to through its imports
    imported: RefCell<PerFile<Vec<&'g Symbol>>>,
}

/// The result of resolving every reference in the graph once.
pub struct Resolution<'g> {
    /// definition key (file, start byte) -> references resolving to it, in
    /// graph symbol order
    usages: FastMap<(FileId, usize), Vec<&'g Symbol>>,
    /// method definition key -> number of member uses (`x.name`) that may
    /// reach it because the receiver's type is unknown
    possible: FastMap<(FileId, usize), usize>,
    /// references that resolved to nothing, by address in the graph
    unresolved: FastSet<*const Symbol>,
    /// imports (file, start byte) that some reference in their file uses
    used_imports: HashSet<(FileId, usize)>,
    /// file -> files it references definitions in
    depends_on: HashMap<FileId, BTreeSet<FileId>>,
    /// file -> files referencing definitions it owns
    depended_by: HashMap<FileId, BTreeSet<FileId>>,
}

/// defs are keyed by language family so .ts and .tsx resolve to each other
/// (see Lang::same_family); every other language is its own family.
fn family(lang: Option<Lang>) -> Option<Lang> {
    match lang {
        Some(Lang::Tsx) => Some(Lang::TypeScript),
        other => other,
    }
}

// kinds a type position can name
fn is_type_def(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::TypeAlias | SymbolKind::Interface | SymbolKind::Class | SymbolKind::Enum
    )
}

impl<'g> Index<'g> {
    pub fn new(graph: &'g Graph) -> Self {
        let mut defs: FastMap<(Option<Lang>, &str), Vec<&Symbol>> = FastMap::default();
        let mut file_defs: FastMap<(FileId, &str), Vec<&Symbol>> = FastMap::default();
        let mut imports: FastMap<(FileId, &str), Vec<&Symbol>> = FastMap::default();
        for s in graph.symbols() {
            match s.role {
                SymbolRole::Def => {
                    defs.entry((family(graph.lang_of(s.file)), s.name.as_str()))
                        .or_default()
                        .push(s);
                    file_defs
                        .entry((s.file, s.name.as_str()))
                        .or_default()
                        .push(s);
                }
                SymbolRole::Import => imports
                    .entry((s.file, s.name.as_str()))
                    .or_default()
                    .push(s),
                SymbolRole::Ref | SymbolRole::MemberRef => {}
            }
        }
        // the graph iterates in hash order, so fix the candidate order here
        for list in defs
            .values_mut()
            .chain(file_defs.values_mut())
            .chain(imports.values_mut())
        {
            list.sort_by_key(|s| (s.file, s.start_byte));
        }
        let module_overrides = rust_mods::path_overrides(graph);
        let mut modules: HashMap<Vec<String>, Vec<FileId>> = HashMap::new();
        for (f, mp) in graph.modules() {
            let mp = module_overrides.get(f).unwrap_or(mp);
            modules.entry(mp.clone()).or_default().push(*f);
        }
        Self {
            graph,
            defs,
            file_defs,
            imports,
            modules,
            module_overrides,
            memo: Memo::default(),
        }
    }

    /// The definitions a reference resolves to. See `Graph::resolve` for the
    /// rules: innermost covering scoped def, then same-file module-level defs,
    /// then imported cross-file defs.
    pub fn resolve(&self, reference: &Symbol) -> Vec<&'g Symbol> {
        // member uses resolve through `member_targets`, never by bare name
        if reference.role == SymbolRole::MemberRef {
            return vec![];
        }
        let found = self.resolve_names(reference);
        if !found.is_empty() || self.graph.lang_of(reference.file) != Some(Lang::Python) {
            return found;
        }
        // python: a bare name no scope or import binds may still be a class
        // attribute read in the class body (`tag = to_json`), so fall back to
        // the methods around it
        self.file_defs
            .get(&(reference.file, reference.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|d| d.kind == SymbolKind::Method)
            .filter(|d| {
                d.scope
                    .is_some_and(|(lo, hi)| reference.start_byte >= lo && reference.start_byte < hi)
            })
            .collect()
    }

    fn resolve_names(&self, reference: &Symbol) -> Vec<&'g Symbol> {
        let g = self.graph;
        let lang = g.lang_of(reference.file);
        let candidates: &[&Symbol] = self
            .defs
            .get(&(family(lang), reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        // rust `crate::a::helper`: the qualifier names the module to look in
        if lang == Some(Lang::Rust) {
            if let Some(prefix) = reference.module.as_deref() {
                return self.resolve_qualified(reference, prefix, candidates);
            }
        }

        // `ns.member` of a namespace import: look in the imported module
        if reference.module.is_some()
            && matches!(lang, Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript))
        {
            return self.resolve_ns_member(reference, candidates);
        }

        // a scoped def in the same file whose range covers the reference
        // shadows everything outer; the innermost (smallest) one wins.
        let same_file: &[&Symbol] = self
            .file_defs
            .get(&(reference.file, reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let python = lang == Some(Lang::Python);
        // js/ts: a module-level method (a class or object literal member) is
        // reached through its object; a function nested in a method also
        // carries the method kind but has a scope and is found above
        let by_object = python
            || matches!(lang, Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript));
        let innermost = same_file
            .iter()
            .copied()
            // python: a method is reached through an object, never by bare name
            .filter(|d| !(python && d.kind == SymbolKind::Method))
            .filter_map(|d| d.scope.map(|(lo, hi)| (d, lo, hi)))
            .filter(|(_, lo, hi)| reference.start_byte >= *lo && reference.start_byte < *hi)
            // python: a later def of the same name in one scope rebinds it, so
            // among equals the nearest def before the reference wins
            .min_by_key(|(d, lo, hi)| {
                let rebind = if python && d.start_byte <= reference.start_byte {
                    usize::MAX - d.start_byte
                } else {
                    usize::MAX
                };
                (hi - lo, rebind)
            });
        if let Some((def, lo, hi)) = innermost {
            if def.attributed {
                return self.cfg_twins(same_file, lo, hi);
            }
            // typescript declaration merging: a value and a type (or overload
            // signatures) with one name in one scope are one declaration
            if family(lang) == Some(Lang::TypeScript) {
                let mut merged: Vec<&Symbol> = same_file
                    .iter()
                    .copied()
                    .filter(|d| d.scope == Some((lo, hi)))
                    .collect();
                // a module-level const is scoped to the whole file while its
                // `type` twin is not; a type position names the type
                if reference.kind == SymbolKind::TypeRef {
                    merged.extend(same_file.iter().copied().filter(|d| {
                        d.scope.is_none() && is_type_def(d.kind)
                    }));
                }
                return merged;
            }
            return vec![def];
        }

        if lang == Some(Lang::Rust) {
            if let Some(imp) = self.block_import(reference) {
                return vec![imp];
            }
        }

        // a module-level def in the reference's own file wins next
        let local: Vec<&Symbol> = if lang == Some(Lang::Rust) {
            self.rust_local_defs(reference, same_file)
        } else {
            same_file
                .iter()
                .copied()
                .filter(|d| d.scope.is_none() && !(by_object && d.kind == SymbolKind::Method))
                .collect()
        };
        if !local.is_empty() {
            // go: a package cannot declare a name twice, so a same-named
            // top-level def in a sibling file is its build-tag twin
            // (`//go:build tag` / `!tag`); a use may reach either
            if lang == Some(Lang::Go) && local.iter().all(|d| d.container.is_none()) {
                let dir = g.raw_dir_of(reference.file);
                let mut all = local;
                all.extend(candidates.iter().copied().filter(|d| {
                    d.scope.is_none()
                        && d.container.is_none()
                        && d.file != reference.file
                        && g.raw_dir_of(d.file) == dir
                }));
                return all;
            }
            return local;
        }

        // go: every file in one directory is one package, so a top-level def
        // in a sibling file resolves without an import.
        if lang == Some(Lang::Go) {
            let dir = g.raw_dir_of(reference.file);
            let sibling: Vec<&Symbol> = candidates
                .iter()
                .copied()
                .filter(|d| {
                    d.scope.is_none() && d.container.is_none() && g.raw_dir_of(d.file) == dir
                })
                .collect();
            if !sibling.is_empty() {
                return sibling;
            }
        }

        // cross-file only if the referencing file imports the name. a
        // qualified import resolves through the module tree: its prefix names
        // a target module, and a file whose module path matches wins. when no
        // loaded file matches, fall back to any same-language file (the
        // permissive behavior for a flat set of files).
        let imports: &[&Symbol] = self
            .imports
            .get(&(reference.file, reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if imports.is_empty() {
            // rust: the name may come in through a `use path::*`
            if lang == Some(Lang::Rust) {
                return self.resolve_via_globs(reference, candidates);
            }
            return vec![];
        }
        // a bare npm package import never has a project definition behind it.
        let js_like = matches!(lang, Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript));
        if js_like
            && imports.iter().all(|imp| {
                imp.module
                    .as_deref()
                    .is_some_and(|m| {
                        crate::module::is_bare_package_specifier(m)
                            && !self.graph.packages().is_workspace(m)
                    })
            })
        {
            return imports.to_vec();
        }
        // everything below depends only on the referencing file and the name,
        // so the many references to one imported name share one answer
        // (rust's re-export walk also reads the reference, so it is left out)
        if lang == Some(Lang::Rust) {
            return self.resolve_imported(reference, imports, candidates, lang, js_like);
        }
        if let Some(hit) = self
            .memo
            .imported
            .borrow()
            .get(&reference.file)
            .and_then(|m| m.get(reference.name.as_str()))
        {
            return hit.clone();
        }
        let found = self.resolve_imported(reference, imports, candidates, lang, js_like);
        self.memo
            .imported
            .borrow_mut()
            .entry(reference.file)
            .or_default()
            .insert(reference.name.clone(), found.clone());
        found
    }

    /// The cross-file tail of `resolve_names`: the name is imported, so look
    /// for its definition in the module the import names.
    fn resolve_imported(
        &self,
        reference: &Symbol,
        imports: &[&'g Symbol],
        candidates: &[&'g Symbol],
        lang: Option<Lang>,
        js_like: bool,
    ) -> Vec<&'g Symbol> {
        let target_files: HashSet<FileId> = imports
            .iter()
            .filter_map(|imp| imp.module.as_deref())
            .filter_map(|prefix| self.target_module(reference.file, prefix))
            .filter_map(|t| self.modules.get(t.as_slice()))
            .flatten()
            .copied()
            .collect();
        // cross-language files may share a module path, but candidates are
        // language-filtered, so they never produce a cross-language match.
        let precise = !target_files.is_empty();
        let found: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| {
                d.scope.is_none()
                    && d.file != reference.file
                    && (!precise || target_files.contains(&d.file))
            })
            .collect();
        // rust: the imported module may only re-export the name (`pub use`)
        if found.is_empty() && precise && lang == Some(Lang::Rust) {
            let mut files: Vec<FileId> = target_files.into_iter().collect();
            files.sort();
            return self.rust_reexported(reference, &files, imports, candidates);
        }
        // js/ts: the imported module may be a barrel that re-exports the name
        if found.is_empty() && precise && js_like {
            let through: Vec<&Symbol> = self
                .barrel_defs(&target_files, candidates)
                .into_iter()
                .filter(|d| d.file != reference.file)
                .collect();
            if !through.is_empty() {
                return through;
            }
        }
        // an import of an external module still binds its name: with no
        // project definition behind it, the reference resolves to the import.
        if found.is_empty() && lang.is_some_and(|l| l.imports_bind_locally()) {
            return imports.to_vec();
        }
        found
    }

    /// A file's module path: a rust `#[path]` declaration's, else its own.
    fn module_of(&self, file: FileId) -> &[String] {
        self.module_overrides
            .get(&file)
            .map(Vec::as_slice)
            .unwrap_or_else(|| self.graph.module_of(file))
    }

    /// The module path an import prefix in `file` points at: a tsconfig path
    /// alias first (ts/tsx), then the language's own import grammar.
    pub(super) fn target_module(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        if let Some(hit) = self
            .memo
            .target_module
            .borrow()
            .get(&file)
            .and_then(|m| m.get(prefix))
        {
            return hit.clone();
        }
        let found = self.target_module_uncached(file, prefix);
        self.memo
            .target_module
            .borrow_mut()
            .entry(file)
            .or_default()
            .insert(prefix.to_string(), found.clone());
        found
    }

    fn target_module_uncached(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let g = self.graph;
        let lang = g.lang_of(file)?;
        if matches!(lang, Lang::TypeScript | Lang::Tsx) {
            if let Some(t) = g.ts_aliases().resolve(prefix) {
                return Some(t);
            }
        }
        // a workspace package named by a bare specifier: its exports map
        if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
            if let Some(cands) = g.packages().resolve(prefix) {
                return cands
                    .iter()
                    .find(|c| self.modules.contains_key(*c))
                    .or(cands.first())
                    .cloned();
            }
        }
        crate::module::resolve_import(self.module_of(file), g.dir_of(file), prefix, lang)
    }

    /// Whether a qualified import names a module that is one of the loaded
    /// files.
    pub fn import_targets_project(&self, import: &Symbol) -> bool {
        import
            .module
            .as_deref()
            .and_then(|prefix| self.target_module(import.file, prefix))
            .is_some_and(|t| self.modules.contains_key(t.as_slice()))
    }

    /// Imports that bring each definition into another file, keyed by the
    /// definition's (file, start byte): one per importing line. Kept apart
    /// from `Resolution` so diagnostics do not pay for it.
    pub fn import_counts(&self) -> HashMap<(FileId, usize), usize> {
        let mut out: HashMap<(FileId, usize), usize> = HashMap::new();
        for imp in self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::Import)
        {
            // resolve the imported name as a use in the importing file; the
            // resolver already follows the import (and rust re-exports)
            let as_use = Symbol {
                role: SymbolRole::Ref,
                module: None,
                scope: None,
                ..imp.clone()
            };
            let mut seen: HashSet<(FileId, usize)> = HashSet::new();
            for d in self.resolve(&as_use) {
                if d.role == SymbolRole::Def
                    && d.file != imp.file
                    && seen.insert((d.file, d.start_byte))
                {
                    *out.entry((d.file, d.start_byte)).or_default() += 1;
                }
            }
        }
        out
    }
}
