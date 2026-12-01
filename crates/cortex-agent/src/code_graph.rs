//! The code graph: nodes and `contains` edges here, the resolved links in
//! code_graph_edges.rs. One `resolve_all` pass feeds all of it.

use std::collections::{BTreeMap, HashMap, HashSet};

use cortex_core::engine::FileShape;
use cortex_core::index::Index;
use cortex_core::{FileId, Symbol, SymbolKind};

use crate::agent::Agent;
use crate::code_graph_types::{AmbiguousUse, CodeGraph, Confidence, Edge, EdgeKind, Node};

/// Path of `path` seen from `root`: `None` when it is not under it. The root
/// matches at a component boundary, so `src2/x` is not under `src`.
fn relative(root: Option<&str>, path: &str) -> Option<String> {
    let Some(root) = root
        .map(|r| r.trim_end_matches('/'))
        .filter(|r| !r.is_empty())
    else {
        return Some(path.to_string());
    };
    if path == root {
        return path.rsplit('/').next().map(str::to_string);
    }
    path.strip_prefix(root)?
        .strip_prefix('/')
        .map(str::to_string)
}

fn is_container(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Class
            | SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Interface
            | SymbolKind::TypeAlias
    )
}

/// State shared by the passes that fill the graph.
pub(crate) struct Builder<'a> {
    pub(crate) agent: &'a Agent,
    /// in-scope files by id, with their path as the graph shows it
    pub(crate) paths: HashMap<FileId, String>,
    shapes: HashMap<FileId, FileShape>,
    /// node id of each in-scope definition, by (file, name start byte)
    pub(crate) def_ids: HashMap<(FileId, usize), String>,
    pub(crate) nodes: BTreeMap<String, Node>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) ambiguous: Vec<AmbiguousUse>,
    /// (def node id, file, byte) of each import line: a js/ts import name is
    /// also captured as a use, and find-usages lists it once, as the import
    pub(crate) import_at: HashSet<(String, FileId, usize)>,
}

impl<'a> Builder<'a> {
    fn new(agent: &'a Agent, root: Option<&str>) -> Self {
        let paths: HashMap<FileId, String> = agent
            .engine
            .open_files()
            .into_iter()
            .filter_map(|f| {
                let path = agent.engine.path_of(f)?;
                Some((f, relative(root, &path)?))
            })
            .collect();
        let shapes = paths
            .keys()
            .filter_map(|&f| Some((f, agent.engine.file_shape(f)?)))
            .collect();
        Self {
            agent,
            paths,
            shapes,
            def_ids: HashMap::new(),
            nodes: BTreeMap::new(),
            edges: Vec::new(),
            ambiguous: Vec::new(),
            import_at: HashSet::new(),
        }
    }

    /// 1-based (line, column) of a byte.
    pub(crate) fn spot(&self, file: FileId, byte: usize) -> (usize, usize) {
        let (line, col, _) = self.agent.engine.line_of(file, byte).unwrap_or_default();
        (line + 1, col + 1)
    }

    /// Adds an edge whose evidence is the name token at `byte` of `file`;
    /// dropped when either end or the evidence file is out of scope.
    pub(crate) fn link(
        &mut self,
        (from, to): (&str, &str),
        kind: EdgeKind,
        confidence: Confidence,
        (file, byte): (FileId, usize),
    ) {
        let Some(path) = self.paths.get(&file) else {
            return;
        };
        if !self.nodes.contains_key(from) || !self.nodes.contains_key(to) {
            return;
        }
        let (line, column) = self.spot(file, byte);
        self.edges.push(Edge {
            from: from.to_string(),
            to: to.to_string(),
            kind,
            confidence,
            path: path.clone(),
            line,
            column,
        });
    }

    fn add_files(&mut self) {
        for path in self.paths.values() {
            self.nodes.entry(path.clone()).or_insert_with(|| Node {
                id: path.clone(),
                kind: "file".into(),
                name: path.clone(),
                path: path.clone(),
                line: 1,
                public: true,
                container: None,
            });
        }
    }

    /// One node per outline definition, and the `contains` edges: a file owns
    /// each def, a type owns its members defined in the same file.
    fn add_defs(&mut self, defs: &[Symbol]) {
        let mut types: HashMap<(FileId, &str), &Symbol> = HashMap::new();
        for d in defs.iter().filter(|d| is_container(d.kind)) {
            types.entry((d.file, d.name.as_str())).or_insert(d);
        }
        for d in defs {
            let Some(path) = self.paths.get(&d.file) else {
                continue;
            };
            let (line, _) = self.spot(d.file, d.start_byte);
            let id = format!("{path}#{}@{line}", d.name);
            self.def_ids.insert((d.file, d.start_byte), id.clone());
            self.nodes.entry(id.clone()).or_insert_with(|| Node {
                id,
                kind: d.kind.label().into(),
                name: d.name.clone(),
                path: path.clone(),
                line,
                public: d.exported,
                container: d.container.clone(),
            });
        }
        for d in defs {
            let Some(id) = self.def_ids.get(&(d.file, d.start_byte)).cloned() else {
                continue;
            };
            let owner = d
                .container
                .as_deref()
                .and_then(|c| types.get(&(d.file, c)))
                .filter(|t| t.start_byte != d.start_byte)
                .and_then(|t| self.def_ids.get(&(t.file, t.start_byte)))
                .or_else(|| self.paths.get(&d.file))
                .cloned();
            if let Some(owner) = owner {
                self.link(
                    (&owner, &id),
                    EdgeKind::Contains,
                    Confidence::Exact,
                    (d.file, d.start_byte),
                );
            }
        }
    }

    /// The node a use at `byte` belongs to: its enclosing def, else its file.
    pub(crate) fn enclosing(&self, file: FileId, byte: usize) -> Option<&String> {
        self.shapes
            .get(&file)
            .and_then(|s| s.enclosing_def_start(byte))
            .and_then(|start| self.def_ids.get(&(file, start)))
            .or_else(|| self.paths.get(&file))
    }

    pub(crate) fn is_call(&self, file: FileId, byte: usize) -> bool {
        self.shapes.get(&file).is_some_and(|s| s.is_call(byte))
    }

    fn finish(mut self) -> CodeGraph {
        self.edges.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
        self.edges.dedup_by(|a, b| a.key() == b.key());
        self.ambiguous
            .sort_unstable_by(|a, b| a.key().cmp(&b.key()));
        CodeGraph {
            nodes: self.nodes.into_values().collect(),
            edges: self.edges,
            ambiguous: self.ambiguous,
        }
    }
}

impl Agent {
    /// The project as a typed graph: a node per file and per outline
    /// definition, and an edge per resolved link (contains, imports, calls,
    /// references, inherits) with its evidence location. `root` keeps the
    /// files under that path prefix, shown relative to it. Same input gives
    /// the same graph, nodes sorted by id and edges by their key.
    pub fn code_graph(&self, root: Option<&str>) -> CodeGraph {
        let graph = self.engine.graph();
        let defs: Vec<Symbol> = graph
            .definitions()
            .into_iter()
            .filter(|d| !d.kind.is_navigation_only())
            .collect();
        let mut b = Builder::new(self, root);
        b.add_files();
        b.add_defs(&defs);
        let index = Index::new(graph);
        let resolution = index.resolve_all();
        b.add_imports(&index);
        b.add_uses(&defs, &resolution, &index);
        b.add_inherits(&index);
        b.finish()
    }
}
