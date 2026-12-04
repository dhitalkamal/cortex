use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use ropey::Rope;
use tree_sitter::{Language, Parser, Query, Tree};

use tree_sitter_highlight::{HighlightConfiguration, Highlighter};

use crate::graph::Graph;
use crate::highlight::{self, HlSpan, HIGHLIGHT_NAMES};
use crate::index::Index;
use crate::intent::QuickFix;
use crate::lang::Lang;
use crate::parse::reparse;
use crate::symbols;
use crate::types::{FileId, Symbol};

/// (dir, file name) of a json file that may be a tsconfig or one of its
/// `extends` bases (`tsconfig.base.json`, `configs/node.json`); `dir` is ""
/// at the root, `/` separated. package.json is handled on its own.
fn json_config(path: &str) -> Option<(String, String)> {
    let norm = path.replace('\\', "/");
    let (dir, name) = norm.rsplit_once('/').unwrap_or(("", norm.as_str()));
    if !name.ends_with(".json") || name == "package.json" {
        return None;
    }
    Some((dir.trim_start_matches("./").to_string(), name.to_string()))
}

// bases are small; this keeps lockfiles and data dumps out of memory
const MAX_CONFIG_BYTES: usize = 256 * 1024;

/// The directory of a go.mod path ("" at the root), `/` separated.
fn go_mod_dir(path: &str) -> Option<String> {
    let norm = path.replace('\\', "/");
    let dir = match norm.rsplit_once('/') {
        Some((dir, "go.mod")) => dir,
        None if norm == "go.mod" => "",
        _ => return None,
    };
    Some(dir.trim_start_matches("./").to_string())
}

/// The directory of a file named `name` ("" at the root), `/` separated.
fn dir_of_named(path: &str, name: &str) -> Option<String> {
    let norm = path.replace('\\', "/");
    let dir = match norm.rsplit_once('/') {
        Some((dir, file)) if file == name => dir,
        None if norm == name => "",
        _ => return None,
    };
    Some(dir.trim_start_matches("./").to_string())
}

/// The directory of a package.json path ("" at the root), `/` separated.
fn package_json_dir(path: &str) -> Option<String> {
    let norm = path.replace('\\', "/");
    match norm.rsplit_once('/') {
        Some((dir, "package.json")) => Some(dir.to_string()),
        None if norm == "package.json" => Some(String::new()),
        _ => None,
    }
}

/// (dir, file name) of a `vitest.config.*` or `jest.config.*` path.
fn runner_config(path: &str) -> Option<(String, String)> {
    let norm = path.replace('\\', "/");
    let (dir, name) = norm.rsplit_once('/').unwrap_or(("", norm.as_str()));
    let stem = name.split('.').next()?;
    let is_config = matches!(stem, "vitest" | "jest") && name[stem.len()..].starts_with(".config.");
    is_config.then(|| (dir.to_string(), name.to_string()))
}

mod bound_uses;
mod code_links;
pub use code_links::{FileShape, InheritLink};
mod callees;
mod callers;
mod callers_infer;
mod enclosing;
mod extract_call_ret;
mod extract_check;
mod extract_decl;
mod extract_ret;
mod extract_value;
mod http;
mod infer;
mod infer_bounds;
mod infer_lookup;
mod infer_memo;
#[cfg(test)]
mod infer_memo_tests;
mod infer_nodes;
mod infer_pat;
mod infer_tuples;
mod infer_visible;
mod infer_wrap;
mod inline_value;
mod into_goto;
mod keyword_uses;
mod lint;
mod mutate;
mod path_goto;
mod quickfix_types;
mod refactor;
mod rename_alias;
mod rename_shorthand;
mod self_keyword;
mod syntax_goto;

/// A language activated in this session: its grammar, tags query, and (if the
/// grammar's highlight query is valid) a highlight configuration, built on first
/// use.
struct LangState {
    language: Language,
    query: symbols::TagsQuery,
    bindings: Query,
    returns: Query,
    value_bindings: Query,
    highlight: Option<HighlightConfiguration>,
}

struct FileState {
    lang: Lang,
    rope: Rope,
    tree: Tree,
}

/// The Cortex engine. Holds activated languages, open files, and the semantic
/// graph, and applies intents against them.
pub struct Engine {
    parser: Parser,
    langs: HashMap<Lang, LangState>,
    // ordered: walks over files must not depend on per-engine hash seeds,
    // or "first match" lookups answer differently on every load
    files: BTreeMap<FileId, FileState>,
    ids: HashMap<String, FileId>,
    next_id: FileId,
    graph: Graph,
    // per-file binding tables shared while a batch query runs, see infer_memo
    binds_memo: Mutex<Option<infer_memo::Memo>>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            parser: Parser::new(),
            langs: HashMap::new(),
            files: BTreeMap::new(),
            ids: HashMap::new(),
            next_id: 0,
            graph: Graph::new(),
            binds_memo: Mutex::new(None),
        }
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn text(&self, file: FileId) -> String {
        self.files[&file].rope.to_string()
    }

    /// The path a file was opened under.
    pub fn path_of(&self, file: FileId) -> Option<String> {
        self.ids
            .iter()
            .find(|(_, id)| **id == file)
            .map(|(path, _)| path.clone())
    }

    /// The (0-based line, 0-based column, trimmed line text) at a byte offset —
    /// enough to build a human/agent-readable location.
    pub fn line_of(&self, file: FileId, byte: usize) -> Option<(usize, usize, String)> {
        let f = self.files.get(&file)?;
        let line = f.rope.byte_to_line(byte);
        let column = byte - f.rope.line_to_byte(line);
        let text = f.rope.line(line).to_string().trim_end().to_string();
        Some((line, column, text))
    }

    fn activate(&mut self, lang: Lang) {
        if self.langs.contains_key(&lang) {
            return;
        }
        let language = lang.ts_language();
        // member uses ride along in the same pass as the tags
        let tags = format!(
            "{}{}",
            lang.tags_query(),
            crate::member_refs::extra_patterns(lang)
        );
        let query = symbols::TagsQuery::new(&language, &tags).expect("valid tags query");
        let bindings = Query::new(&language, lang.bindings_query()).expect("valid bindings query");
        let returns = Query::new(&language, lang.returns_query()).expect("valid returns query");
        let value_bindings =
            Query::new(&language, lang.value_bindings_query()).expect("valid value-bindings query");
        let highlight = HighlightConfiguration::new(
            language.clone(),
            "source",
            &lang.highlights_query(),
            "",
            "",
        )
        .ok()
        .map(|mut config| {
            config.configure(HIGHLIGHT_NAMES);
            config
        });
        self.langs.insert(
            lang,
            LangState {
                language,
                query,
                bindings,
                returns,
                value_bindings,
                highlight,
            },
        );
    }

    /// Syntax-highlight spans for a file (non-overlapping, in source order).
    pub fn highlights(&self, file: FileId) -> Vec<HlSpan> {
        let Some(state) = self.files.get(&file) else {
            return vec![];
        };
        let Some(config) = self
            .langs
            .get(&state.lang)
            .and_then(|l| l.highlight.as_ref())
        else {
            return vec![];
        };
        let source = state.rope.to_string();
        let mut highlighter = Highlighter::new();
        highlight::compute(&mut highlighter, config, source.as_bytes())
    }

    /// Open a file, parse it cold, and index its symbols. Returns its id.
    pub fn open(&mut self, path: &str, text: &str) -> FileId {
        let lang = Lang::from_path(path).expect("unsupported extension");
        self.activate(lang);

        let rope = Rope::from_str(text);
        self.parser
            .set_language(&self.langs[&lang].language)
            .unwrap();
        let tree = if lang == Lang::TypeScript {
            crate::ts_asi::parse_ts(&mut self.parser, &rope)
        } else {
            reparse(&mut self.parser, &rope, None)
        };

        // a path already open is replaced in place: a fresh id would leave the
        // old copy in the graph with no path, doubling every query
        let id = match self.ids.get(path) {
            Some(&id) => id,
            None => {
                let id = self.next_id;
                self.next_id += 1;
                self.ids.insert(path.to_string(), id);
                id
            }
        };

        let syms = symbols::extract(&self.langs[&lang].query, &tree, &rope, id, lang);
        self.graph.set_file(id, syms);
        self.graph.set_file_lang(id, lang);
        self.graph
            .set_file_ifaces(id, go_iface_methods(lang, &tree, &rope));
        self.graph
            .set_file_crate_aliases(id, crate::crate_alias::crate_aliases(lang, &tree, &rope));
        self.graph
            .set_file_default_export(id, crate::ts_default::default_export(lang, &tree, &rope));
        self.graph
            .set_file_rust_blocks(id, crate::rust_blocks::rust_blocks(lang, &tree, &rope));
        self.graph
            .set_file_rust_returns(id, crate::rust_returns::rust_returns(lang, &tree, &rope));
        self.graph
            .set_file_py_classes(id, crate::python_classes::py_classes(lang, &tree, &rope));
        self.graph
            .set_file_module(id, crate::module::module_path(path));
        self.graph.set_file_dir(id, crate::module::dir_path(path));
        self.graph
            .set_file_raw_dir(id, crate::module::raw_dir_key(path));
        self.graph
            .set_file_raw_path(id, crate::module::raw_path_key(path));
        self.files.insert(id, FileState { lang, rope, tree });
        id
    }

    /// Load many files at once (path, text) as one program - the whole-program
    /// entry point. Files with an unknown extension or already loaded are
    /// skipped; returns how many were newly indexed. The engine stays a VFS: a
    /// caller (or `Agent::load_project`) does the filesystem read and hands text
    /// in here. Once loaded, resolution, find-usages, the dependency graph, and
    /// the overview see the complete program, not just hand-opened files.
    pub fn load_files(&mut self, files: Vec<(String, String)>) -> usize {
        let mut loaded = 0;
        for (path, text) in files {
            // tsconfig.json has no language but carries ts path aliases, and
            // other json files may be the bases it extends
            if let Some((dir, name)) = json_config(&path) {
                if text.len() <= MAX_CONFIG_BYTES {
                    self.graph.add_ts_config(&dir, &name, &text);
                }
                continue;
            }
            if let Some(dir) = go_mod_dir(&path) {
                self.graph.add_go_mod(&dir, &text);
                continue;
            }
            // Cargo.toml names the rust crate whose src/ it sits above
            if let Some(dir) = dir_of_named(&path, "Cargo.toml") {
                self.graph.add_cargo_manifest(&dir, &text);
                continue;
            }
            if let Some(dir) = package_json_dir(&path) {
                self.graph.add_package_json(&dir, &text);
                continue;
            }
            if Lang::from_path(&path).is_none() || self.ids.contains_key(&path) {
                continue;
            }
            // a vitest/jest config is source, but also marks its dir's runner
            if let Some((dir, name)) = runner_config(&path) {
                self.graph.add_runner_config(&dir, &name);
            }
            self.open(&path, &text);
            loaded += 1;
        }
        // tsconfig extends may name packages, so build rules after package.json
        self.graph.finalize_ts_aliases();
        // a project has been loaded as one program: enable closed-world checks.
        self.graph.set_whole_program(true);
        loaded
    }

    pub fn id_of(&self, path: &str) -> Option<FileId> {
        self.ids.get(path).copied()
    }

    /// Whether any open file's path satisfies `matches`; the caller owns the
    /// notion of "under a root" so it can match at a path boundary.
    pub fn has_path_where(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.ids.keys().any(|p| matches(p))
    }

    /// All open file ids, sorted — the basis for a project overview.
    pub fn open_files(&self) -> Vec<FileId> {
        let mut ids: Vec<FileId> = self.files.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Quick-fixes available at a position (create a missing definition, remove
    /// an unused one). Each is an `Intent`, applied through the normal path.
    pub fn quick_fixes(&self, file: FileId, byte: usize) -> Vec<QuickFix> {
        match self.files.get(&file) {
            Some(state) => crate::quickfix::for_position(
                &self.graph,
                &state.tree,
                &state.rope,
                state.lang,
                file,
                byte,
                &|s, e| self.arg_type(file, s, e),
            ),
            None => vec![],
        }
    }

    fn tree_of(&self, file: FileId) -> Option<&Tree> {
        self.files.get(&file).map(|f| &f.tree)
    }

    /// Types that implement or extend `name` (incoming type hierarchy).
    pub fn subtypes(&self, name: &str) -> Vec<Symbol> {
        self.related(|edge| (edge.sup == name).then(|| edge.sub.clone()))
    }

    /// Types `name` implements or extends (outgoing type hierarchy).
    pub fn supertypes(&self, name: &str) -> Vec<Symbol> {
        self.related(|edge| (edge.sub == name).then(|| edge.sup.clone()))
    }

    /// Files this file depends on: it references a definition living in them.
    pub fn dependencies_of(&self, file: FileId) -> Vec<FileId> {
        Index::new(&self.graph).resolve_all().dependencies_of(file)
    }

    /// Dependencies of many files from a single resolution pass, in the order
    /// of `files`. Each entry matches `dependencies_of` for that file.
    pub fn dependencies_of_all(&self, files: &[FileId]) -> Vec<Vec<FileId>> {
        let res = Index::new(&self.graph).resolve_all();
        files.iter().map(|f| res.dependencies_of(*f)).collect()
    }

    /// Files that depend on this file: they reference a definition it owns.
    pub fn dependents_of(&self, file: FileId) -> Vec<FileId> {
        Index::new(&self.graph).resolve_all().dependents_of(file)
    }

    fn related(&self, pick: impl Fn(&crate::inherit::Edge) -> Option<String>) -> Vec<Symbol> {
        let mut names = std::collections::HashSet::new();
        for state in self.files.values() {
            let src = state.rope.to_string();
            for edge in crate::inherit::edges(&state.tree, &src) {
                if let Some(n) = pick(&edge) {
                    names.insert(n);
                }
            }
        }
        self.graph
            .definitions()
            .into_iter()
            .filter(|d| names.contains(&d.name))
            .collect()
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// go: the method names declared by a file's top-level interface types.
/// Walks only `type` declarations, not whole function bodies.
pub(crate) fn go_iface_methods(lang: Lang, tree: &tree_sitter::Tree, rope: &Rope) -> Vec<String> {
    let mut out = Vec::new();
    if lang != Lang::Go {
        return out;
    }
    let root = tree.root_node();
    let mut c = root.walk();
    for decl in root.named_children(&mut c) {
        if decl.kind() != "type_declaration" {
            continue;
        }
        let mut stack = vec![decl];
        while let Some(n) = stack.pop() {
            if n.kind() == "method_elem" {
                if let Some(name) = n.child_by_field_name("name") {
                    out.push(rope.byte_slice(name.byte_range()).to_string());
                }
                continue;
            }
            let mut k = n.walk();
            stack.extend(n.named_children(&mut k));
        }
    }
    out
}
