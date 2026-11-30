use std::collections::{BTreeSet, HashMap};

use cortex_core::index::Index;
use cortex_core::{Engine, FileId, Severity, Symbol, SymbolRole};

use crate::types::{
    DefInfo, DependencyReport, DiagnosticInfo, FileSummary, Location, ProjectOverview,
    SymbolContext, SymbolSummary,
};

/// The AI-native surface over the engine. Every method maps to a tool an LLM
/// agent would call: structured semantic queries in, intents out. The agent
/// operates on the same graph the human window renders — never on raw text —
/// so its edits go through the engine's validated mutation path.
pub struct Agent {
    pub(crate) engine: Engine,
    /// fingerprint of each file's text as last read from or written to disk;
    /// `save` compares against it (see agent_save.rs)
    pub(crate) baselines: HashMap<FileId, u64>,
    /// directories given to `load_project`, without a trailing `/`; entry
    /// point detection reads manifests from disk under them
    pub(crate) roots: Vec<String>,
}

impl Agent {
    pub fn new() -> Self {
        Self {
            engine: Engine::new(),
            baselines: HashMap::new(),
            roots: Vec::new(),
        }
    }

    pub fn source(&self, file: FileId) -> String {
        self.engine.text(file)
    }

    /// The id of an already-loaded file by path (opened or loaded via a project).
    pub fn id_of(&self, path: &str) -> Option<FileId> {
        self.engine.id_of(path)
    }

    /// Byte offset of a named definition in a file — how an agent turns a
    /// name it found into a position it can query or edit at.
    pub fn locate(&self, file: FileId, name: &str) -> Option<usize> {
        self.engine
            .graph()
            .definitions()
            .into_iter()
            .filter(|d| d.file == file && d.name == name)
            // a method and a field may share a name: the method wins
            .min_by_key(|d| d.kind.is_navigation_only())
            .map(|d| d.start_byte)
    }

    /// Project outline: every definition and its usage count.
    pub fn outline(&self) -> Vec<DefInfo> {
        // one index and one resolution pass for the whole outline, not one per def
        let graph = self.engine.graph();
        let index = Index::new(graph);
        let resolution = index.resolve_all();
        // an import line is a use too, the same way find_usages lists it
        let imports = index.import_counts();
        graph
            .definitions()
            .into_iter()
            // fields are for navigation, not for the compact views
            .filter(|d| !d.kind.is_navigation_only())
            .map(|d| {
                let imported = imports.get(&(d.file, d.start_byte)).copied().unwrap_or(0);
                self.def_info_with(&d, resolution.use_count(&d) + imported)
            })
            .collect()
    }

    /// Why the definition at a position may have no visible uses and still
    /// not be dead (see `SymbolContext::reached`).
    pub fn reached_at(&self, file: FileId, byte: usize) -> Option<&'static str> {
        let def = self.def_at(file, byte)?;
        self.engine.graph().reach_note(&def)
    }

    /// The semantic context card for the symbol at a position.
    pub fn context(&self, file: FileId, byte: usize) -> Option<SymbolContext> {
        let def = self.def_at(file, byte)?;
        let defined_at = self.location(&def);
        // code uses first, then the import lines, as find_usages lists them
        let imports = self
            .engine
            .graph()
            .importers(&def)
            .into_iter()
            .map(|i| Location {
                kind: Some("import"),
                ..self.location(&i)
            });
        let usages: Vec<Location> = crate::agent_nav::dedup_import_lines(
            self.usage_locations(&def)
                .into_iter()
                .chain(imports)
                .collect(),
        );
        Some(SymbolContext {
            name: def.name.clone(),
            kind: def.kind.label().into(),
            signature: defined_at.snippet.clone(),
            defined_at,
            usage_count: usages.len(),
            usages,
            reached: self.engine.graph().reach_note(&def),
        })
    }

    /// On-the-fly analysis across all open files, for the agent to act on.
    pub fn diagnostics(&self) -> Vec<DiagnosticInfo> {
        self.engine
            .diagnostics()
            .into_iter()
            .map(|d| {
                let (line, column, snippet) = self
                    .engine
                    .line_of(d.file, d.start_byte)
                    .unwrap_or_default();
                DiagnosticInfo {
                    severity: match d.severity {
                        Severity::Error => "error".into(),
                        Severity::Warning => "warning".into(),
                    },
                    message: d.message,
                    location: Location {
                        path: self.engine.path_of(d.file).unwrap_or_default(),
                        line: line + 1,
                        column: column + 1,
                        snippet,
                        kind: None,
                    },
                }
            })
            .collect()
    }

    /// Definitions that call `name` (the incoming call hierarchy).
    pub fn callers(&self, file: FileId, name: &str) -> Vec<DefInfo> {
        self.callers_at(file, name, None)
    }

    /// `callers` for the def on 1-based `line` when several share the name.
    pub fn callers_at(&self, file: FileId, name: &str, line: Option<usize>) -> Vec<DefInfo> {
        self.engine
            .callers_at(file, name, line)
            .into_iter()
            .map(|d| self.def_info(&d))
            .collect()
    }

    /// Definitions `name` calls (the outgoing call hierarchy).
    pub fn callees(&self, file: FileId, name: &str) -> Vec<DefInfo> {
        self.callees_at(file, name, None)
    }

    /// `callees` for the def on 1-based `line` when several share the name.
    pub fn callees_at(&self, file: FileId, name: &str, line: Option<usize>) -> Vec<DefInfo> {
        self.engine
            .callees_at(file, name, line)
            .into_iter()
            .map(|d| self.def_info(&d))
            .collect()
    }

    /// A compact architecture map: every file's definitions and dependencies.
    pub fn overview(&self) -> ProjectOverview {
        let open = self.engine.open_files();
        // group definitions by file once (already ordered by file, position)
        let mut by_file: std::collections::HashMap<FileId, Vec<SymbolSummary>> =
            std::collections::HashMap::new();
        for d in self.engine.graph().definitions() {
            if d.kind.is_navigation_only() {
                continue;
            }
            by_file.entry(d.file).or_default().push(SymbolSummary {
                name: d.name,
                kind: d.kind.label().into(),
                public: d.exported,
            });
        }
        // one resolution pass for every file's dependency edges
        let deps = self.engine.dependencies_of_all(&open);
        let files = open
            .into_iter()
            .zip(deps)
            .map(|(f, dep_ids)| {
                let symbols = by_file.remove(&f).unwrap_or_default();
                let depends_on = dep_ids
                    .into_iter()
                    .filter_map(|d| self.engine.path_of(d))
                    .collect();
                FileSummary {
                    path: self.engine.path_of(f).unwrap_or_default(),
                    symbols,
                    depends_on,
                }
            })
            .collect();
        ProjectOverview {
            files,
            problem_count: self.engine.diagnostics().len(),
        }
    }

    /// A file's dependencies and dependents in the module graph.
    pub fn dependencies(&self, file: FileId) -> DependencyReport {
        let paths = |files: Vec<FileId>| -> Vec<String> {
            files
                .into_iter()
                .filter_map(|f| self.engine.path_of(f))
                .collect()
        };
        DependencyReport {
            depends_on: paths(self.engine.dependencies_of(file)),
            depended_by: paths(self.engine.dependents_of(file)),
        }
    }

    /// The methods defined on a type.
    pub fn methods(&self, type_name: &str) -> Vec<DefInfo> {
        self.engine
            .graph()
            .methods_of(type_name)
            .iter()
            .map(|d| self.def_info(d))
            .collect()
    }

    /// Types that implement or extend `name` (incoming type hierarchy).
    pub fn subtypes(&self, name: &str) -> Vec<DefInfo> {
        self.engine
            .subtypes(name)
            .iter()
            .map(|d| self.def_info(d))
            .collect()
    }

    /// Types `name` implements or extends (outgoing type hierarchy).
    pub fn supertypes(&self, name: &str) -> Vec<DefInfo> {
        self.engine
            .supertypes(name)
            .iter()
            .map(|d| self.def_info(d))
            .collect()
    }

    fn def_info(&self, d: &Symbol) -> DefInfo {
        self.def_info_with(d, self.engine.graph().total_uses(d))
    }

    fn def_info_with(&self, d: &Symbol, usage_count: usize) -> DefInfo {
        DefInfo {
            usage_count,
            location: self.location(d),
            kind: d.kind.label().into(),
            name: d.name.clone(),
            public: d.exported,
            reached: self.engine.graph().reach_note(d),
        }
    }

    // a refactor that changed nothing lists no changed files

    pub(crate) fn def_at(&self, file: FileId, byte: usize) -> Option<Symbol> {
        // symbol_at skips member uses: those reach their def by receiver type
        let Some(sym) = self.engine.graph().symbol_at(file, byte) else {
            return self.member_target(file, byte);
        };
        if sym.role == SymbolRole::Def {
            Some(sym.clone())
        } else {
            self.engine.graph().resolve(sym).into_iter().next()
        }
    }

    pub(crate) fn location(&self, s: &Symbol) -> Location {
        let (line, column, snippet) = self
            .engine
            .line_of(s.file, s.start_byte)
            .unwrap_or_default();
        Location {
            path: self.engine.path_of(s.file).unwrap_or_default(),
            line: line + 1,
            column: column + 1,
            snippet,
            kind: None,
        }
    }

    pub(crate) fn record_path(&self, set: &mut BTreeSet<String>, file: FileId) {
        if let Some(path) = self.engine.path_of(file) {
            set.insert(path);
        }
    }
}

impl Default for Agent {
    fn default() -> Self {
        Self::new()
    }
}
