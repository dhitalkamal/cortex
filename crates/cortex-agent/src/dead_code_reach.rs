//! Dead defs: walk the reference graph from the roots (entry points, public
//! API, tests, top-level code of live files) and report the top-level defs
//! nothing reaches.
//!
//! Only free functions, types and constants are reported. A method is live
//! when its type is (it may be called through a trait or dynamically), and
//! any other def (nested, inside an inline rust mod) is treated as live
//! code whose references count as roots.

use std::collections::{BTreeSet, HashMap, HashSet};

use cortex_core::index::{Index, Resolution};
use cortex_core::{FileId, Symbol, SymbolKind};

use crate::agent::Agent;
use crate::dead_code::DeadFinding;
use crate::dead_code_facts::{tongue_of, Facts, Tongue};
use crate::dead_code_mdx::mdx_imported_files;
use crate::dead_code_namespace::namespace_live_files;

pub(crate) type Key = (FileId, usize);

// definition key -> symbols, as built by `importers_map` / `possible_usages_map`
pub(crate) type Buckets = HashMap<Key, Vec<Symbol>>;

pub(crate) fn key(s: &Symbol) -> Key {
    (s.file, s.start_byte)
}

fn is_type(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Class
            | SymbolKind::Interface
            | SymbolKind::TypeAlias
    )
}

/// Everything the walk reads.
pub(crate) struct Scan<'a, 'g> {
    pub(crate) agent: &'a Agent,
    pub(crate) facts: &'a Facts,
    pub(crate) index: &'a Index<'g>,
    pub(crate) res: &'a Resolution<'g>,
    pub(crate) dead_files: &'a BTreeSet<FileId>,
    pub(crate) importers: &'a Buckets,
    pub(crate) possible: &'a Buckets,
}

/// The reference graph between nodes (candidate defs and methods).
pub(crate) struct Graph {
    pub(crate) nodes: HashSet<Key>,
    edges: HashMap<Key, Vec<Key>>,
    roots: HashSet<Key>,
    // type key -> keys of its methods
    methods: HashMap<Key, Vec<Key>>,
}

impl Graph {
    fn live(&self, roots: &HashSet<Key>) -> HashSet<Key> {
        let mut live: HashSet<Key> = roots.clone();
        let mut stack: Vec<Key> = roots.iter().copied().collect();
        while let Some(k) = stack.pop() {
            let next = self
                .edges
                .get(&k)
                .into_iter()
                .chain(self.methods.get(&k))
                .flatten();
            for n in next {
                if live.insert(*n) {
                    stack.push(*n);
                }
            }
        }
        live
    }
}

impl Scan<'_, '_> {
    pub(crate) fn dead_defs(&self) -> Vec<DeadFinding> {
        let engine = &self.agent.engine;
        let defs: Vec<Symbol> = engine
            .graph()
            .definitions()
            .into_iter()
            .filter(|d| !d.kind.is_navigation_only())
            .collect();
        let mut g = self.nodes(&defs);
        self.link(&defs, &mut g);
        self.seed(&defs, &mut g);
        let mut live = g.live(&g.roots);
        // a def an api file imports is exported through it
        // and `import * as ns` can reach any export of the module dynamically
        let namespaced = namespace_live_files(self.agent, self.index, self.dead_files);
        // an mdx page renders what it imports
        let mdx = mdx_imported_files(self.agent);
        let rescued: Vec<Key> = defs
            .iter()
            .filter(|d| g.nodes.contains(&key(d)) && d.exported && !live.contains(&key(d)))
            .filter(|d| {
                namespaced.contains(&d.file)
                    || mdx.contains(&d.file)
                    || self.imported_by_api_file(d)
            })
            .map(key)
            .collect();
        if !rescued.is_empty() {
            g.roots.extend(rescued);
            live = g.live(&g.roots);
        }
        defs.iter()
            .filter(|d| self.is_candidate(d) && !live.contains(&key(d)))
            .map(|d| self.finding(d))
            .collect()
    }

    // a top-level def of a kind worth reporting, in a file that is not a test
    fn is_candidate(&self, d: &Symbol) -> bool {
        let path = self.agent.engine.path_of(d.file).unwrap_or_default();
        let tongue = tongue_of(&path);
        let kind_ok = d.kind == SymbolKind::Function
            || is_type(d.kind)
            // python module constants are read as `mod.X`, which is not modelled
            || (d.kind == SymbolKind::Const && tongue != Some(Tongue::Python));
        kind_ok
            && d.scope.is_none()
            && d.container.is_none()
            && !(tongue == Some(Tongue::Rust) && d.inline_mod.is_some())
            && tongue.is_some()
            && !self.facts.is_test(&path)
    }

    fn nodes(&self, defs: &[Symbol]) -> Graph {
        let type_names: HashSet<&str> = defs
            .iter()
            .filter(|d| self.is_candidate(d) && is_type(d.kind))
            .map(|d| d.name.as_str())
            .collect();
        let mut g = Graph {
            nodes: HashSet::new(),
            edges: HashMap::new(),
            roots: HashSet::new(),
            methods: HashMap::new(),
        };
        let mut by_container: HashMap<&str, Vec<Key>> = HashMap::new();
        for d in defs {
            if self.is_candidate(d) {
                g.nodes.insert(key(d));
            } else if let Some(c) = d.container.as_deref().filter(|c| type_names.contains(c)) {
                let live_file = !self
                    .facts
                    .is_test(&self.agent.engine.path_of(d.file).unwrap_or_default());
                if matches!(d.kind, SymbolKind::Method | SymbolKind::Function) && live_file {
                    g.nodes.insert(key(d));
                    by_container.entry(c).or_default().push(key(d));
                }
            }
        }
        for d in defs
            .iter()
            .filter(|d| self.is_candidate(d) && is_type(d.kind))
        {
            if let Some(ms) = by_container.get(d.name.as_str()) {
                g.methods.entry(key(d)).or_default().extend(ms);
            }
        }
        g
    }

    // edges owner -> target for every reference; references from outside any
    // node (top-level code, tests, free defs) make their target a root
    fn link(&self, defs: &[Symbol], g: &mut Graph) {
        for d in defs {
            let target = key(d);
            for r in self.res.usages_of(d) {
                self.record_use(g, target, r.file, r.start_byte);
            }
        }
        self.link_python_aliases(defs, g);
        self.link_ts_aliases(defs, g);
    }

    // one reference to `target` at a byte of a file: an edge from its owner
    // node, or a root when the owner is not a node
    pub(crate) fn record_use(&self, g: &mut Graph, target: Key, file: FileId, byte: usize) {
        let engine = &self.agent.engine;
        let in_test = self
            .facts
            .is_test(&engine.path_of(file).unwrap_or_default());
        let owner = engine.enclosing_def(file, byte).map(|o| (file, o));
        match owner {
            _ if in_test => {
                g.roots.insert(target);
            }
            Some(o) if o == target => {}
            Some(o) if g.nodes.contains(&o) => {
                g.edges.entry(o).or_default().push(target);
            }
            None if self.dead_files.contains(&file) => {}
            _ => {
                g.roots.insert(target);
            }
        }
    }

    // entry point defs, defs with a reach note, and public api
    fn seed(&self, defs: &[Symbol], g: &mut Graph) {
        let engine = &self.agent.engine;
        let entries: HashSet<(&str, usize, &str)> = self
            .facts
            .entries
            .iter()
            .map(|e| (e.path.as_str(), e.line, e.name.as_str()))
            .collect();
        let graph = engine.graph();
        for d in defs.iter().filter(|d| g.nodes.contains(&key(d))) {
            let path = engine.path_of(d.file).unwrap_or_default();
            let line = engine.line_of(d.file, d.start_byte).map_or(0, |l| l.0 + 1);
            let reached = graph.reach_note(d).is_some_and(|n| n != "exported");
            if reached
                || entries.contains(&(path.as_str(), line, d.name.as_str()))
                || self.facts.is_public_api(&path, d.exported)
                || self.facts.is_runtime_called(&path, &d.name)
            {
                g.roots.insert(key(d));
            }
        }
    }

    fn imported_by_api_file(&self, d: &Symbol) -> bool {
        self.importers.get(&key(d)).into_iter().flatten().any(|i| {
            let p = self.agent.engine.path_of(i.file).unwrap_or_default();
            i.file != d.file && self.facts.is_api_file(&p)
        })
    }

    fn finding(&self, d: &Symbol) -> DeadFinding {
        let here = self.agent.location(d);
        let engine = &self.agent.engine;
        let mut uses: Vec<(String, usize)> = self
            .res
            .usages_of(d)
            .iter()
            .filter(|r| {
                !(r.file == d.file
                    && engine.enclosing_def(r.file, r.start_byte) == Some(d.start_byte))
            })
            .map(|r| {
                let l = self.agent.location(r);
                (l.path, l.line)
            })
            .collect();
        if uses.is_empty() {
            let imports = self.importers.get(&key(d)).into_iter().flatten();
            let maybe = self.possible.get(&key(d)).into_iter().flatten();
            uses = imports
                .chain(maybe)
                .map(|r| {
                    let l = self.agent.location(r);
                    (l.path, l.line)
                })
                .collect();
        }
        uses.sort();
        let (confidence, at) = match uses.first() {
            None => ("exact", (here.path.clone(), here.line)),
            Some(u) => ("possible", u.clone()),
        };
        DeadFinding {
            path: here.path,
            line: here.line,
            kind: "def",
            name: d.name.clone(),
            confidence,
            evidence: format!("{}:{}", at.0, at.1),
        }
    }
}
