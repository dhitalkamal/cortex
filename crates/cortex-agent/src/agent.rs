use std::collections::BTreeSet;

use cortex_core::{Engine, FileId, Intent, Severity, Symbol, SymbolRole};

use crate::types::{
    DefInfo, DependencyReport, DiagnosticInfo, EditReport, FileSummary, Location, ProjectOverview,
    SymbolContext, SymbolSummary,
};

/// The AI-native surface over the engine. Every method maps to a tool an LLM
/// agent would call: structured semantic queries in, intents out. The agent
/// operates on the same graph the human window renders — never on raw text —
/// so its edits go through the engine's validated mutation path.
pub struct Agent {
    engine: Engine,
}

impl Agent {
    pub fn new() -> Self {
        Self {
            engine: Engine::new(),
        }
    }

    pub fn open(&mut self, path: &str, text: &str) -> FileId {
        self.engine.open(path, text)
    }

    /// Load an entire project rooted at `root`: walk the filesystem for indexable
    /// source files, read them, and hand them to the engine as one program.
    /// Returns how many files were newly indexed. This is where the agent side
    /// does filesystem I/O; the engine itself stays a VFS. After this, queries
    /// like find-usages and the dependency graph see the whole program.
    pub fn load_project(&mut self, root: &str) -> usize {
        let mut files = Vec::new();
        collect_sources(std::path::Path::new(root), &mut files);
        self.engine.load_files(files)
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
            .find(|d| d.file == file && d.name == name)
            .map(|d| d.start_byte)
    }

    /// Project outline: every definition and its usage count.
    pub fn outline(&self) -> Vec<DefInfo> {
        self.engine
            .graph()
            .definitions()
            .into_iter()
            .map(|d| self.def_info(&d))
            .collect()
    }

    /// The semantic context card for the symbol at a position.
    pub fn context(&self, file: FileId, byte: usize) -> Option<SymbolContext> {
        let def = self.def_at(file, byte)?;
        let defined_at = self.location(&def);
        let usages: Vec<Location> = self
            .engine
            .graph()
            .usages(&def)
            .iter()
            .map(|u| self.location(u))
            .collect();
        Some(SymbolContext {
            name: def.name.clone(),
            kind: def.kind.label().into(),
            signature: defined_at.snippet.clone(),
            defined_at,
            usage_count: usages.len(),
            usages,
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
                    },
                }
            })
            .collect()
    }

    /// Definitions that call `name` (the incoming call hierarchy).
    pub fn callers(&self, file: FileId, name: &str) -> Vec<DefInfo> {
        self.engine
            .callers(file, name)
            .into_iter()
            .map(|d| self.def_info(&d))
            .collect()
    }

    /// Definitions `name` calls (the outgoing call hierarchy).
    pub fn callees(&self, file: FileId, name: &str) -> Vec<DefInfo> {
        self.engine
            .callees(file, name)
            .into_iter()
            .map(|d| self.def_info(&d))
            .collect()
    }

    /// A compact architecture map: every file's definitions and dependencies.
    pub fn overview(&self) -> ProjectOverview {
        let files = self
            .engine
            .open_files()
            .into_iter()
            .map(|f| {
                let symbols = self
                    .engine
                    .graph()
                    .definitions()
                    .into_iter()
                    .filter(|d| d.file == f)
                    .map(|d| SymbolSummary {
                        name: d.name,
                        kind: d.kind.label().into(),
                        public: d.exported,
                    })
                    .collect();
                let depends_on = self
                    .engine
                    .dependencies_of(f)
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
        DefInfo {
            usage_count: self.engine.graph().usages(d).len(),
            location: self.location(d),
            kind: d.kind.label().into(),
            name: d.name.clone(),
            public: d.exported,
        }
    }

    pub fn goto_definition(&self, file: FileId, byte: usize) -> Vec<Location> {
        // A plain symbol under the cursor resolves through the graph; a method
        // call (nothing captured there) resolves by the receiver's type.
        let via_graph: Vec<Location> = match self.engine.graph().symbol_at(file, byte) {
            Some(s) => self
                .engine
                .graph()
                .resolve(s)
                .iter()
                .map(|d| self.location(d))
                .collect(),
            None => vec![],
        };
        if !via_graph.is_empty() {
            return via_graph;
        }
        self.engine
            .resolve_method_call(file, byte)
            .iter()
            .map(|d| self.location(d))
            .collect()
    }

    pub fn find_usages(&self, file: FileId, byte: usize) -> Vec<Location> {
        match self.def_at(file, byte) {
            Some(d) => self
                .engine
                .graph()
                .usages(&d)
                .iter()
                .map(|u| self.location(u))
                .collect(),
            None => vec![],
        }
    }

    /// Rename through the engine: the agent supplies a position and a new name,
    /// the engine resolves the symbol and rewrites exactly its occurrences.
    pub fn rename(&mut self, file: FileId, byte: usize, new_name: &str) -> EditReport {
        let mut changed: BTreeSet<String> = BTreeSet::new();
        if let Some(def) = self.def_at(file, byte) {
            self.record_path(&mut changed, def.file);
            for u in self.engine.graph().usages(&def) {
                self.record_path(&mut changed, u.file);
            }
        }
        let r = self.engine.apply(Intent::Rename {
            file,
            byte,
            to: new_name.to_string(),
        });
        EditReport {
            applied: r.occurrences > 0,
            occurrences: r.occurrences,
            changed_files: changed.into_iter().collect(),
        }
    }

    pub fn edit(&mut self, file: FileId, start: usize, old_end: usize, text: &str) -> EditReport {
        let r = self.engine.apply(Intent::Edit {
            file,
            start,
            old_end,
            text: text.to_string(),
        });
        EditReport {
            applied: true,
            occurrences: r.occurrences,
            changed_files: vec![self.engine.path_of(file).unwrap_or_default()],
        }
    }

    /// Quick-fix titles available for an unresolved reference named `name`.
    pub fn quick_fixes(&self, file: FileId, name: &str) -> Vec<String> {
        match self.unresolved_byte(file, name) {
            Some(byte) => self
                .engine
                .quick_fixes(file, byte)
                .into_iter()
                .map(|f| f.title)
                .collect(),
            None => vec![],
        }
    }

    /// Apply the first available quick-fix for an unresolved reference, through
    /// the intent path.
    pub fn apply_quick_fix(&mut self, file: FileId, name: &str) -> EditReport {
        let none = EditReport {
            applied: false,
            occurrences: 0,
            changed_files: vec![],
        };
        let Some(byte) = self.unresolved_byte(file, name) else {
            return none;
        };
        match self.engine.quick_fixes(file, byte).into_iter().next() {
            Some(fix) => {
                self.engine.apply(fix.to_intent());
                EditReport {
                    applied: true,
                    occurrences: 1,
                    changed_files: vec![self.engine.path_of(file).unwrap_or_default()],
                }
            }
            None => none,
        }
    }

    /// The byte of a symbol a fix can target: an unresolved reference to create,
    /// or a definition to remove.
    fn unresolved_byte(&self, file: FileId, name: &str) -> Option<usize> {
        let unresolved_ref = self
            .engine
            .graph()
            .references()
            .into_iter()
            .find(|r| r.file == file && r.name == name && self.engine.graph().resolve(r).is_empty())
            .map(|r| r.start_byte);
        unresolved_ref
            .or_else(|| {
                self.engine
                    .graph()
                    .definitions()
                    .into_iter()
                    .find(|d| d.file == file && d.name == name)
                    .map(|d| d.start_byte)
            })
            .or_else(|| {
                self.engine
                    .graph()
                    .imports_named(name)
                    .into_iter()
                    .find(|i| i.file == file)
                    .map(|i| i.start_byte)
            })
    }

    /// Extract a byte range into a new function; replaces the range with a call.
    pub fn extract_function(
        &mut self,
        file: FileId,
        start: usize,
        end: usize,
        name: &str,
    ) -> EditReport {
        let r = self.engine.apply(Intent::Extract {
            file,
            start,
            end,
            name: name.to_string(),
        });
        EditReport {
            applied: r.occurrences > 0,
            occurrences: r.occurrences,
            changed_files: vec![self.engine.path_of(file).unwrap_or_default()],
        }
    }

    /// Inline the local variable at a position: its uses become its initializer
    /// and the declaration is removed. A no-op (applied=false) when the variable
    /// is shadowed, reassigned, or not a simple local binding.
    pub fn inline_variable(&mut self, file: FileId, byte: usize) -> EditReport {
        let r = self.engine.apply(Intent::InlineVariable { file, byte });
        EditReport {
            applied: r.occurrences > 0,
            occurrences: r.occurrences,
            changed_files: vec![self.engine.path_of(file).unwrap_or_default()],
        }
    }

    fn def_at(&self, file: FileId, byte: usize) -> Option<Symbol> {
        let sym = self.engine.graph().symbol_at(file, byte)?;
        if sym.role == SymbolRole::Def {
            Some(sym.clone())
        } else {
            self.engine.graph().resolve(sym).into_iter().next()
        }
    }

    fn location(&self, s: &Symbol) -> Location {
        let (line, column, snippet) = self
            .engine
            .line_of(s.file, s.start_byte)
            .unwrap_or_default();
        Location {
            path: self.engine.path_of(s.file).unwrap_or_default(),
            line: line + 1,
            column: column + 1,
            snippet,
        }
    }

    fn record_path(&self, set: &mut BTreeSet<String>, file: FileId) {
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

/// Collect indexable source files under `root` as (path, text), skipping
/// ignored dirs, dot directories, and anything the root .gitignore matches.
/// Ignore rules apply to paths relative to the root, so a root that itself
/// lives inside e.g. build/ still loads. Unreadable entries are silently
/// skipped - a project should load as much as it can.
fn collect_sources(root: &std::path::Path, out: &mut Vec<(String, String)>) {
    let ignore = std::fs::read_to_string(root.join(".gitignore"))
        .map(|t| cortex_core::gitignore::Gitignore::parse(&t))
        .unwrap_or_default();
    walk(root, "", &ignore, out);
}

// rel is dir's path relative to the root ("" at the root), `/` separated.
// ignored directories are pruned before descending.
fn walk(
    dir: &std::path::Path,
    rel: &str,
    ignore: &cortex_core::gitignore::Gitignore,
    out: &mut Vec<(String, String)>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let child = if rel.is_empty() {
            name.to_string()
        } else {
            format!("{rel}/{name}")
        };
        let is_dir = path.is_dir();
        if ignore.matches(&child, is_dir) {
            continue;
        }
        if is_dir {
            if !name.starts_with('.')
                && !cortex_core::workspace::IGNORED_DIRS.contains(&name.as_ref())
            {
                walk(&path, &child, ignore, out);
            }
        } else if let Some(p) = path.to_str() {
            if cortex_core::workspace::should_index(&child) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.push((p.to_string(), text));
                }
            }
        }
    }
}
