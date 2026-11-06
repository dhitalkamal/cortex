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

mod fxmap;
mod imported;
mod members;
mod resolve_all;
pub(crate) use resolve_all::imports_from_enum;
mod crate_aliases;
mod rust_globs;
mod rust_local;
mod rust_mods;
mod rust_module_uses;
mod rust_qualified;
mod targets;
mod trait_assoc;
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
    /// struct fields by (language, name). Kept apart from `defs` and
    /// `file_defs` so no bare name can ever resolve to a field: fields are
    /// reached only through member uses (`x.f`, `T { f }`)
    field_defs: FastMap<(Option<Lang>, &'g str), Vec<&'g Symbol>>,
    /// rust enum variants by (language, name). Also kept out of `defs` and
    /// `file_defs`: a variant is reached through a qualified path
    /// (`Enum::V`), never by bare name, so a project `Ok` variant cannot
    /// capture prelude `Ok(..)`. Only qualified rust paths look here.
    variant_defs: FastMap<(Option<Lang>, &'g str), Vec<&'g Symbol>>,
    /// files by module path. A rust file inside a crate (see
    /// `Graph::crate_of`) has its path prefixed with `crate:<name>`, so two
    /// crates' `routing` modules are different keys
    modules: HashMap<Vec<String>, Vec<FileId>>,
    /// crate-prefixed module paths, for the rust files that have a crate
    crate_modules: HashMap<FileId, Vec<String>>,
    /// go: one file's module path per package directory (raw dir key), so an
    /// import path that names a directory can hit `modules`
    go_pkgs: HashMap<String, Vec<String>>,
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
        let mut field_defs: FastMap<(Option<Lang>, &str), Vec<&Symbol>> = FastMap::default();
        let mut variant_defs: FastMap<(Option<Lang>, &str), Vec<&Symbol>> = FastMap::default();
        for s in graph.symbols() {
            match s.role {
                SymbolRole::Def if s.kind == SymbolKind::Variant => variant_defs
                    .entry((family(graph.lang_of(s.file)), s.name.as_str()))
                    .or_default()
                    .push(s),
                SymbolRole::Def if s.kind == SymbolKind::Field => field_defs
                    .entry((family(graph.lang_of(s.file)), s.name.as_str()))
                    .or_default()
                    .push(s),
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
            .chain(field_defs.values_mut())
            .chain(variant_defs.values_mut())
        {
            list.sort_by_key(|s| (s.file, s.start_byte));
        }
        let module_overrides = rust_mods::path_overrides(graph);
        let mut modules: HashMap<Vec<String>, Vec<FileId>> = HashMap::new();
        let mut crate_modules: HashMap<FileId, Vec<String>> = HashMap::new();
        let mut go_pkgs: HashMap<String, Vec<String>> = HashMap::new();
        for (f, mp) in graph.modules() {
            let mp = module_overrides.get(f).unwrap_or(mp);
            let in_crate = (graph.lang_of(*f) == Some(Lang::Rust))
                .then(|| graph.crate_of(*f))
                .flatten();
            if let Some(name) = in_crate {
                let key = crate_key(name, mp);
                crate_modules.insert(*f, key.clone());
                modules.entry(key).or_default().push(*f);
                continue;
            }
            modules.entry(mp.clone()).or_default().push(*f);
            if graph.lang_of(*f) == Some(Lang::Go) {
                // smallest path wins so the pick does not depend on hash order
                let rep = go_pkgs.entry(graph.raw_dir_of(*f).to_string()).or_default();
                if rep.is_empty() || mp < rep {
                    *rep = mp.clone();
                }
            }
        }
        crate_aliases::mirror_crate_aliases(graph, &crate_modules, &mut modules);
        Self {
            graph,
            defs,
            file_defs,
            imports,
            field_defs,
            variant_defs,
            modules,
            crate_modules,
            go_pkgs,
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
        let mut found = self.resolve_names(reference);
        if matches!(reference.kind, SymbolKind::PathRef | SymbolKind::CallRef) {
            found.retain(|d| d.kind.in_namespace_of(reference.kind));
        }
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
        let all: &[&Symbol] = self
            .defs
            .get(&(family(lang), reference.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        // a callee or a path qualifier never sees the other namespace, so a
        // `mod x` cannot hide the `use ..::x` a glob brings in; copying only
        // when such a def is there keeps the common case free
        let in_ns: Vec<&Symbol>;
        let ns_ref = matches!(reference.kind, SymbolKind::PathRef | SymbolKind::CallRef);
        let other_ns = ns_ref && all.iter().any(|d| !d.kind.in_namespace_of(reference.kind));
        let candidates: &[&Symbol] = if other_ns {
            in_ns = all
                .iter()
                .copied()
                .filter(|d| d.kind.in_namespace_of(reference.kind))
                .collect();
            &in_ns
        } else {
            all
        };

        // rust `crate::a::helper`: the qualifier names the module to look in
        if lang == Some(Lang::Rust) {
            if let Some(prefix) = reference.module.as_deref() {
                // a qualified path may name a variant (`Enum::V`); merge only
                // when a variant of that name exists, which is rare
                return match self
                    .variant_defs
                    .get(&(family(lang), reference.name.as_str()))
                {
                    Some(variants) => {
                        let merged: Vec<&'g Symbol> =
                            candidates.iter().chain(variants).copied().collect();
                        self.resolve_qualified(reference, prefix, &merged)
                    }
                    None => self.resolve_qualified(reference, prefix, candidates),
                };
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
        let by_object =
            python || matches!(lang, Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript));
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
                    merged.extend(
                        same_file
                            .iter()
                            .copied()
                            .filter(|d| d.scope.is_none() && is_type_def(d.kind)),
                    );
                }
                return merged;
            }
            return vec![def];
        }

        if lang == Some(Lang::Rust) {
            if let Some(imp) = self.block_import(reference) {
                let variant = self.imported_variant(reference, imp);
                if !variant.is_empty() {
                    return variant;
                }
                // followed like a module-level import, but only into loaded
                // modules: `use std::io::Write` in a fn must not widen to a
                // project `Write`
                if self.import_reaches_project(reference.file, imp) {
                    let found = self.resolve_imported(reference, &[imp], candidates, lang, false);
                    if !found.is_empty() {
                        return found;
                    }
                }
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
                imp.module.as_deref().is_some_and(|m| {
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
}

/// A module path inside a named crate: `["crate:<name>", ..path]`.
pub(crate) fn crate_key(name: &str, path: &[String]) -> Vec<String> {
    let mut key = Vec::with_capacity(path.len() + 1);
    key.push(format!("crate:{name}"));
    key.extend(path.iter().cloned());
    key
}
