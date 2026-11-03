//! Lookup index over a graph snapshot. Built once per call (or once per bulk
//! pass), it makes reference resolution cost proportional to the number of
//! same-named candidates instead of the whole symbol table. `Graph::resolve`
//! delegates here so there is a single resolution implementation.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::graph::Graph;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

mod rust_module_uses;
mod rust_mods;
mod rust_qualified;

/// Borrowed lookup tables over one graph. Candidate lists keep the graph's
/// symbol iteration order, so results match a plain scan exactly.
pub struct Index<'g> {
    graph: &'g Graph,
    /// definitions by (language of their file, name)
    defs: HashMap<(Option<Lang>, &'g str), Vec<&'g Symbol>>,
    /// definitions by (file, name): the same-file shadowing checks look here,
    /// so a common local name does not scan every file's bindings
    file_defs: HashMap<(FileId, &'g str), Vec<&'g Symbol>>,
    /// imports by (file, bound name)
    imports: HashMap<(FileId, &'g str), Vec<&'g Symbol>>,
    /// files by module path
    modules: HashMap<Vec<String>, Vec<FileId>>,
    /// module paths set by rust `#[path]` mod declarations, over the file path
    module_overrides: HashMap<FileId, Vec<String>>,
}

/// The result of resolving every reference in the graph once.
pub struct Resolution<'g> {
    /// definition key (file, start byte) -> references resolving to it, in
    /// graph symbol order
    usages: HashMap<(FileId, usize), Vec<&'g Symbol>>,
    /// references that resolved to nothing, by address in the graph
    unresolved: HashSet<*const Symbol>,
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

impl<'g> Index<'g> {
    pub fn new(graph: &'g Graph) -> Self {
        let mut defs: HashMap<(Option<Lang>, &str), Vec<&Symbol>> = HashMap::new();
        let mut file_defs: HashMap<(FileId, &str), Vec<&Symbol>> = HashMap::new();
        let mut imports: HashMap<(FileId, &str), Vec<&Symbol>> = HashMap::new();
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
                SymbolRole::Ref => {}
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
        }
    }

    /// The definitions a reference resolves to. See `Graph::resolve` for the
    /// rules: innermost covering scoped def, then same-file module-level defs,
    /// then imported cross-file defs.
    pub fn resolve(&self, reference: &Symbol) -> Vec<&'g Symbol> {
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

        // a scoped def in the same file whose range covers the reference
        // shadows everything outer; the innermost (smallest) one wins.
        let same_file: &[&Symbol] = self
            .file_defs
            .get(&(reference.file, reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let python = lang == Some(Lang::Python);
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
            // `#[cfg]` twins declared in one block are alternatives: all of
            // them are what the reference means
            if def.attributed {
                return same_file
                    .iter()
                    .copied()
                    .filter(|d| d.attributed && d.scope == Some((lo, hi)))
                    .collect();
            }
            return vec![def];
        }

        // a rust `use` inside a block wins over module-level items there
        if lang == Some(Lang::Rust) {
            let block_import = self
                .imports
                .get(&(reference.file, reference.name.as_str()))
                .into_iter()
                .flatten()
                .copied()
                .filter_map(|i| i.scope.map(|(lo, hi)| (i, lo, hi)))
                .filter(|(_, lo, hi)| reference.start_byte >= *lo && reference.start_byte < *hi)
                .min_by_key(|(_, lo, hi)| hi - lo);
            if let Some((imp, _, _)) = block_import {
                return vec![imp];
            }
        }

        // a module-level def in the reference's own file wins next.
        // (a rust impl member is not a module-level name, so it never hides an
        // import of the same name: `use std::fmt;` next to `fn fmt`; a `mod x;`
        // is in the module namespace, so a value use of `x` means the import)
        let imported_here = self.imports.contains_key(&(reference.file, reference.name.as_str()));
        let skip_members = lang == Some(Lang::Rust) && imported_here;
        let local: Vec<&Symbol> = same_file
            .iter()
            .copied()
            .filter(|d| {
                d.scope.is_none()
                    && !(skip_members
                        && (d.container.is_some()
                            || (d.kind == crate::types::SymbolKind::Module && !reference.quiet)))
            })
            .collect();
        if !local.is_empty() {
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
                    .is_some_and(crate::module::is_bare_package_specifier)
            })
        {
            return imports.to_vec();
        }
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
            let name = reference.name.as_str();
            let found = self.defs_through_reexports(&files, name, candidates, &mut HashSet::new());
            if found.is_empty() {
                // `use super::swap;` names an outside import of the parent module
                let theirs: Vec<&Symbol> = files
                    .iter()
                    .flat_map(|f| self.imports.get(&(*f, name)).into_iter().flatten())
                    .copied()
                    .filter(|imp| !self.import_targets_project(imp))
                    .collect();
                if !theirs.is_empty() {
                    return theirs;
                }
                // `use crate::symbols;` names a module, not a definition
                let modules = self.imports_of_modules(reference.file, imports);
                if !modules.is_empty() {
                    return modules;
                }
                // an item-level macro or glob in the chain may define the name
                if self.chain_is_opaque(&files, name, &mut HashSet::new()) {
                    return imports.to_vec();
                }
                return vec![];
            }
            return found;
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
        let g = self.graph;
        let lang = g.lang_of(file)?;
        if matches!(lang, Lang::TypeScript | Lang::Tsx) {
            if let Some(t) = g.ts_aliases().resolve(prefix) {
                return Some(t);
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

    /// Resolve every reference once and fold the results into reverse maps.
    pub fn resolve_all(&self) -> Resolution<'g> {
        let mut res = Resolution {
            usages: HashMap::new(),
            unresolved: HashSet::new(),
            used_imports: HashSet::new(),
            depends_on: HashMap::new(),
            depended_by: HashMap::new(),
        };
        for r in self.graph.symbols().filter(|s| s.role == SymbolRole::Ref) {
            let resolved = self.resolve(r);
            if resolved.is_empty() {
                res.unresolved.insert(r as *const Symbol);
                continue;
            }
            // ts/js capture an import's name as both an import and a ref at the
            // same node; that ref is the declaration itself, not a use
            let at_import_site = self
                .imports
                .get(&(r.file, r.name.as_str()))
                .is_some_and(|v| v.iter().any(|i| i.start_byte == r.start_byte));
            let mut seen: HashSet<(FileId, usize)> = HashSet::new();
            for d in resolved {
                if seen.insert((d.file, d.start_byte)) {
                    res.usages
                        .entry((d.file, d.start_byte))
                        .or_default()
                        .push(r);
                }
                if d.file != r.file {
                    // reached through a glob, the import itself is in the
                    // other file (`use super::*` over the parent's imports)
                    if d.role == SymbolRole::Import {
                        res.used_imports.insert((d.file, d.start_byte));
                    }
                    // a cross-file hit marks every import of the name used
                    if !at_import_site {
                        for imp in self
                            .imports
                            .get(&(r.file, r.name.as_str()))
                            .into_iter()
                            .flatten()
                        {
                            res.used_imports.insert((imp.file, imp.start_byte));
                        }
                    }
                    res.depends_on.entry(r.file).or_default().insert(d.file);
                    res.depended_by.entry(d.file).or_default().insert(r.file);
                } else if d.role == SymbolRole::Def
                    && d.kind == SymbolKind::Binding
                    && self.graph.lang_of(d.file) == Some(Lang::Python)
                {
                    // python: `from m import x as cls` inside the function that
                    // also assigns `cls` rebinds that local, so reading it uses
                    // the import
                    if let Some((lo, hi)) = d.scope {
                        for imp in self
                            .imports
                            .get(&(r.file, r.name.as_str()))
                            .into_iter()
                            .flatten()
                            .filter(|i| i.start_byte >= lo && i.start_byte < hi)
                        {
                            res.used_imports.insert((imp.file, imp.start_byte));
                        }
                    }
                } else if d.role == SymbolRole::Import && !at_import_site {
                    res.used_imports.insert((d.file, d.start_byte));
                } else if r.inline_mod.is_some() && d.inline_mod != r.inline_mod {
                    // rust: an outer item is only visible inside an inline `mod`
                    // through that mod's own `use super::f`, so that use is used
                    for imp in self
                        .imports
                        .get(&(r.file, r.name.as_str()))
                        .into_iter()
                        .flatten()
                        .filter(|imp| imp.inline_mod == r.inline_mod)
                    {
                        res.used_imports.insert((imp.file, imp.start_byte));
                    }
                }
            }
        }
        self.add_module_uses(&mut res.usages);
        self.mark_path_head_imports(&mut res.used_imports);
        res
    }
}

impl Resolution<'_> {
    /// References that resolve to a definition, in graph symbol order.
    pub fn usages_of(&self, def: &Symbol) -> &[&Symbol] {
        self.usages
            .get(&(def.file, def.start_byte))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Number of references resolving to a definition.
    pub fn usage_count(&self, def: &Symbol) -> usize {
        self.usages_of(def).len()
    }

    /// Whether a reference resolved to nothing.
    pub fn is_unresolved(&self, reference: &Symbol) -> bool {
        self.unresolved.contains(&(reference as *const Symbol))
    }

    /// Whether some reference in the import's file resolves through it.
    pub fn import_is_used(&self, import: &Symbol) -> bool {
        self.used_imports
            .contains(&(import.file, import.start_byte))
    }

    /// Files `file` depends on, sorted.
    pub fn dependencies_of(&self, file: FileId) -> Vec<FileId> {
        self.depends_on
            .get(&file)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Files that depend on `file`, sorted.
    pub fn dependents_of(&self, file: FileId) -> Vec<FileId> {
        self.depended_by
            .get(&file)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }
}
