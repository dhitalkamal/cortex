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
mod let_init_types;
mod links;
pub use links::ImportLinks;
mod members;
mod py_fixtures;
mod py_inherit;
mod py_reexports;
mod py_roots;
mod resolve;
mod resolve_all;
pub(crate) use resolve_all::imports_from_enum;
pub(crate) use trait_assoc::inherent_first;
mod cargo_targets;
mod crate_aliases;
mod rust_globs;
mod rust_local;
mod rust_mods;
mod rust_module_uses;
mod rust_qualified;
mod targets;
mod trait_assoc;
mod ts_dynamic;
mod ts_modules;
mod ts_relative;
mod ts_workspace;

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
    /// the loaded go files of each package directory
    go_dir_files: HashMap<String, Vec<FileId>>,
    /// python module keys by their last segment, so an absolute import can
    /// find the file whose key ends with the dotted path
    py_tails: HashMap<String, Vec<Vec<String>>>,
    py_roots: py_roots::PyRoots,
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
    /// each file's cargo target root, built on the first lookup
    cargo_targets: RefCell<Option<Rc<cargo_targets::CargoTargets>>>,
    /// every rust fn's distinct return texts, built on the first let init
    returns: std::cell::OnceCell<let_init_types::ReturnTable>,
    /// python class tables and subclass closures
    py: py_inherit::PyMemo,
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

/// defs are keyed by language family so .ts, .tsx and .js/.jsx resolve to each other
/// (see Lang::same_family); every other language is its own family.
fn family(lang: Option<Lang>) -> Option<Lang> {
    match lang {
        Some(Lang::Tsx | Lang::JavaScript) => Some(Lang::TypeScript),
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
        let mut go_dir_files: HashMap<String, Vec<FileId>> = HashMap::new();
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
                go_dir_files
                    .entry(graph.raw_dir_of(*f).to_string())
                    .or_default()
                    .push(*f);
                // smallest path wins so the pick does not depend on hash order
                let rep = go_pkgs.entry(graph.raw_dir_of(*f).to_string()).or_default();
                if rep.is_empty() || mp < rep {
                    *rep = mp.clone();
                }
            }
        }
        crate_aliases::mirror_crate_aliases(graph, &crate_modules, &mut modules);
        let mut py_tails: HashMap<String, Vec<Vec<String>>> = HashMap::new();
        for (f, mp) in graph.modules() {
            if graph.lang_of(*f) != Some(Lang::Python) {
                continue;
            }
            if let Some(last) = mp.last() {
                let keys = py_tails.entry(last.clone()).or_default();
                if !keys.contains(mp) {
                    keys.push(mp.clone());
                }
            }
        }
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
            go_dir_files,
            py_tails,
            py_roots: py_roots::PyRoots::build(graph),
            module_overrides,
            memo: Memo::default(),
        }
    }
}

/// A module path inside a named crate: `["crate:<name>", ..path]`.
pub(crate) fn crate_key(name: &str, path: &[String]) -> Vec<String> {
    let mut key = Vec::with_capacity(path.len() + 1);
    key.push(format!("crate:{name}"));
    key.extend(path.iter().cloned());
    key
}
