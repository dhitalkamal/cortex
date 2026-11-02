//! Lookup index over a graph snapshot. Built once per call (or once per bulk
//! pass), it makes reference resolution cost proportional to the number of
//! same-named candidates instead of the whole symbol table. `Graph::resolve`
//! delegates here so there is a single resolution implementation.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::graph::Graph;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolRole};

/// Borrowed lookup tables over one graph. Candidate lists keep the graph's
/// symbol iteration order, so results match a plain scan exactly.
pub struct Index<'g> {
    graph: &'g Graph,
    /// definitions by (language of their file, name)
    defs: HashMap<(Option<Lang>, &'g str), Vec<&'g Symbol>>,
    /// imports by (file, bound name)
    imports: HashMap<(FileId, &'g str), Vec<&'g Symbol>>,
    /// files by module path
    modules: HashMap<&'g [String], Vec<FileId>>,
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
        let mut imports: HashMap<(FileId, &str), Vec<&Symbol>> = HashMap::new();
        for s in graph.symbols() {
            match s.role {
                SymbolRole::Def => defs
                    .entry((family(graph.lang_of(s.file)), s.name.as_str()))
                    .or_default()
                    .push(s),
                SymbolRole::Import => imports
                    .entry((s.file, s.name.as_str()))
                    .or_default()
                    .push(s),
                SymbolRole::Ref => {}
            }
        }
        // the graph iterates in hash order, so fix the candidate order here
        for list in defs.values_mut().chain(imports.values_mut()) {
            list.sort_by_key(|s| (s.file, s.start_byte));
        }
        let mut modules: HashMap<&[String], Vec<FileId>> = HashMap::new();
        for (f, mp) in graph.modules() {
            modules.entry(mp.as_slice()).or_default().push(*f);
        }
        Self {
            graph,
            defs,
            imports,
            modules,
        }
    }

    /// The definitions a reference resolves to. See `Graph::resolve` for the
    /// rules: innermost covering scoped def, then same-file module-level defs,
    /// then imported cross-file defs.
    pub fn resolve(&self, reference: &Symbol) -> Vec<&'g Symbol> {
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
        let innermost = candidates
            .iter()
            .copied()
            .filter(|d| d.file == reference.file)
            .filter_map(|d| d.scope.map(|(lo, hi)| (d, lo, hi)))
            .filter(|(_, lo, hi)| reference.start_byte >= *lo && reference.start_byte < *hi)
            .min_by_key(|(_, lo, hi)| hi - lo);
        if let Some((def, _, _)) = innermost {
            return vec![def];
        }

        // a module-level def in the reference's own file wins next.
        let local: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| d.scope.is_none() && d.file == reference.file)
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
            return self.defs_through_reexports(&files, name, candidates, &mut HashSet::new());
        }
        // an import of an external module still binds its name: with no
        // project definition behind it, the reference resolves to the import.
        if found.is_empty() && lang.is_some_and(|l| l.imports_bind_locally()) {
            return imports.to_vec();
        }
        found
    }

    /// A rust path-qualified reference: the module-level defs named like it in
    /// the files whose module path the qualifier points at.
    fn resolve_qualified(
        &self,
        reference: &Symbol,
        prefix: &str,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let found = match self
            .qualified_target(reference.file, prefix)
            .and_then(|t| self.modules.get(t.as_slice()))
        {
            Some(files) => {
                self.defs_through_reexports(files, &reference.name, candidates, &mut HashSet::new())
            }
            None => vec![],
        };
        if !found.is_empty() {
            return found;
        }
        self.resolve_type_qualified(reference.file, prefix, candidates)
    }

    /// `Config::new` / `crate::cfg::Config::new`: the last qualifier segment is
    /// a type, so match methods on that container. The type's module (written in
    /// the path, or from `use ...::Config`) narrows the files when known.
    fn resolve_type_qualified(
        &self,
        file: FileId,
        prefix: &str,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let (module, ty) = match prefix.rsplit_once("::") {
            Some((m, t)) => (Some(m.to_string()), t),
            None => (None, prefix),
        };
        let methods: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| d.container.as_deref() == Some(ty))
            .collect();
        // `use crate::cfg::Config` records module `crate::cfg`, the type's home
        let module =
            module.or_else(|| self.imports.get(&(file, ty))?.first()?.module.clone());
        let files = module
            .and_then(|m| self.qualified_target(file, &m))
            .and_then(|t| self.modules.get(t.as_slice()));
        if let Some(files) = files {
            let narrowed: Vec<&Symbol> = methods
                .iter()
                .copied()
                .filter(|d| files.contains(&d.file))
                .collect();
            if !narrowed.is_empty() {
                return narrowed;
            }
        }
        methods
    }

    /// Module-level defs of `name` in `files`; when a file has none, follow its
    /// own `use ...::name` (a re-export) to the module that does. `seen` stops
    /// re-export cycles.
    fn defs_through_reexports(
        &self,
        files: &[FileId],
        name: &str,
        candidates: &[&'g Symbol],
        seen: &mut HashSet<FileId>,
    ) -> Vec<&'g Symbol> {
        let found: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| d.scope.is_none() && files.contains(&d.file))
            .collect();
        if !found.is_empty() {
            return found;
        }
        let mut out = Vec::new();
        for &f in files {
            if !seen.insert(f) {
                continue;
            }
            for imp in self.imports.get(&(f, name)).into_iter().flatten() {
                let next = imp
                    .module
                    .as_deref()
                    .and_then(|base| self.qualified_target(f, base))
                    .and_then(|t| self.modules.get(t.as_slice()));
                if let Some(next) = next {
                    out.extend(self.defs_through_reexports(next, name, candidates, seen));
                }
            }
        }
        out
    }

    /// The loaded module a rust path qualifier names. A bare head segment
    /// (`a::b`) is tried as a module brought in by `use x::a;`, then as a child
    /// of the current module, then from the crate root.
    fn qualified_target(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let (head, rest) = match prefix.split_once("::") {
            Some((h, r)) => (h, Some(r)),
            None => (prefix, None),
        };
        if !matches!(head, "crate" | "self" | "super") {
            let mut tries = Vec::new();
            for imp in self.imports.get(&(file, head)).into_iter().flatten() {
                if let Some(base) = imp.module.as_deref() {
                    tries.push(match rest {
                        Some(r) => format!("{base}::{head}::{r}"),
                        None => format!("{base}::{head}"),
                    });
                }
            }
            tries.push(format!("self::{prefix}"));
            for t in tries {
                let target = self.target_module(file, &t);
                if target.as_ref().is_some_and(|t| self.modules.contains_key(t.as_slice())) {
                    return target;
                }
            }
        }
        self.target_module(file, prefix)
    }

    /// The module path an import prefix in `file` points at: a tsconfig path
    /// alias first (ts/tsx), then the language's own import grammar.
    fn target_module(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let g = self.graph;
        let lang = g.lang_of(file)?;
        if matches!(lang, Lang::TypeScript | Lang::Tsx) {
            if let Some(t) = g.ts_aliases().resolve(prefix) {
                return Some(t);
            }
        }
        crate::module::resolve_import(g.module_of(file), g.dir_of(file), prefix, lang)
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
                } else if d.role == SymbolRole::Import && !at_import_site {
                    res.used_imports.insert((d.file, d.start_byte));
                }
            }
        }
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
