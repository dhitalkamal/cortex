//! Navigation queries: goto-definition and find-usages, as locations an
//! agent or an editor can act on.

use cortex_core::index::Index;
use cortex_core::{FileId, Symbol, SymbolRole};

use crate::agent::Agent;
use crate::types::Location;

impl Agent {
    /// Where goto lands for a definition: a module declared with `mod x;`
    /// lands in its own file, the way an editor jumps; anything else (an
    /// inline `mod x { .. }` included) lands on the definition itself.
    fn definition_locations(&self, d: &Symbol) -> Vec<Location> {
        let files = Index::new(self.engine.graph()).module_decl_files(d);
        if files.is_empty() {
            return vec![self.location(d)];
        }
        self.file_start_locations(files)
    }

    /// A path segment naming a crate or a module lands on the first line of
    /// the module's file.
    fn path_segment_locations(&self, file: FileId, byte: usize) -> Vec<Location> {
        let Some(path) = self.engine.path_segment_prefix(file, byte) else {
            return vec![];
        };
        let files = Index::new(self.engine.graph()).rust_path_files(file, &path);
        self.file_start_locations(files)
    }

    fn file_start_locations(&self, files: Vec<FileId>) -> Vec<Location> {
        files
            .into_iter()
            .map(|f| Location {
                path: self.engine.path_of(f).unwrap_or_default(),
                line: 1,
                column: 1,
                snippet: self.engine.line_of(f, 0).map(|l| l.2).unwrap_or_default(),
                kind: None,
            })
            .collect()
    }

    pub fn goto_definition(&self, file: FileId, byte: usize) -> Vec<Location> {
        // `Self` is a builtin to the resolver: its enclosing impl, trait or
        // type decides where it lands
        let via_self = self.engine.self_keyword_targets(file, byte);
        if !via_self.is_empty() {
            let mut out: Vec<Location> = Vec::new();
            for d in &via_self {
                for l in self.definition_locations(d) {
                    // a type on the header's own line (a blanket impl's
                    // `T`) is listed once
                    if !out.iter().any(|o| o.path == l.path && o.line == l.line) {
                        out.push(l);
                    }
                }
            }
            return out;
        }
        let via_syntax = self.engine.syntax_targets(file, byte);
        if !via_syntax.is_empty() {
            return via_syntax
                .iter()
                .flat_map(|d| self.definition_locations(d))
                .collect();
        }
        // A plain symbol under the cursor resolves through the graph; a method
        // call (nothing captured there) resolves by the receiver's type.
        let via_graph: Vec<Location> = match self.engine.graph().symbol_at(file, byte) {
            Some(s) => self
                .engine
                .graph()
                .resolve(s)
                .iter()
                // an outside enum's glob (`use E::*`) only says the name may
                // come from there, which is not a definition; nor is the
                // `self` of `use a::b::{self}` (its range does not spell `b`)
                .filter(|d| {
                    !(d.role == SymbolRole::Import
                        && (d.name == "*" || d.end_byte - d.start_byte != d.name.len()))
                })
                .flat_map(|d| self.definition_locations(d))
                .collect(),
            None => vec![],
        };
        if !via_graph.is_empty() {
            return via_graph;
        }
        let via_path = self.path_segment_locations(file, byte);
        if !via_path.is_empty() {
            return via_path;
        }
        let via_type: Vec<Location> = self
            .engine
            .resolve_method_call(file, byte)
            .iter()
            .map(|d| self.location(d))
            .collect();
        if !via_type.is_empty() {
            return via_type;
        }
        let via_into: Vec<Location> = self
            .engine
            .into_call_targets(file, byte)
            .iter()
            .map(|d| self.location(d))
            .collect();
        if !via_into.is_empty() {
            return via_into;
        }
        // last: a member use the index already pinned (a field key in a
        // struct literal or pattern); find-usages counts the same ones
        self.engine
            .graph()
            .member_definitions(file, byte)
            .iter()
            .map(|d| self.location(d))
            .collect()
    }
    /// Call sites of the def at a position, then the import lines that bring
    /// it into other files, tagged `kind: "import"`.
    pub fn find_usages(&self, file: FileId, byte: usize) -> Vec<Location> {
        let Some(d) = self.def_at(file, byte) else {
            return vec![];
        };
        let graph = self.engine.graph();
        // one index for every part: building it is most of a call's cost
        let index = Index::new(graph);
        let imports = graph
            .importers_in(&index, &d)
            .into_iter()
            .map(|i| Location {
                kind: Some("import"),
                ..self.location(&i)
            });
        // `self` / `super` / `Self` naming it: listed, never renamed or counted
        let keywords = self
            .engine
            .keyword_uses_in(&index, &d)
            .into_iter()
            .map(|k| Location {
                kind: Some("keyword"),
                ..self.location(&k)
            });
        // a trait's associated type: its impls' `type X = ..` and their uses,
        // listed like keywords and never renamed or counted
        let impls = graph
            .impl_assoc_uses_in(&index, &d)
            .into_iter()
            .map(|s| Location {
                kind: Some("impl"),
                ..self.location(&s)
            });
        let usages = self
            .usage_locations_in(&index, &d)
            .into_iter()
            .chain(imports)
            .collect();
        dedup_import_lines(usages)
            .into_iter()
            .chain(keywords)
            .chain(impls)
            .collect()
    }
    /// Exact uses first, then member uses (`x.name`) whose receiver type is
    /// unknown, tagged `kind: "maybe"`. They are listed so a method is never
    /// reported dead while a same-named call exists, but tagged so callers
    /// can tell them from resolved uses. Rename never touches them.
    pub(crate) fn usage_locations(&self, def: &Symbol) -> Vec<Location> {
        self.usage_locations_in(&Index::new(self.engine.graph()), def)
    }

    fn usage_locations_in(&self, index: &Index, def: &Symbol) -> Vec<Location> {
        let graph = self.engine.graph();
        let exact = graph
            .usages_in(index, def)
            .into_iter()
            .map(|u| self.location(&u));
        // calls through a generic bound or on a tuple type like goto does
        let (typed, rest) = self
            .engine
            .split_bound_uses(def, graph.possible_usages_in(index, def));
        let typed = typed.into_iter().map(|u| self.location(&u));
        let maybe = rest.into_iter().map(|u| Location {
            kind: Some("maybe"),
            ..self.location(&u)
        });
        exact.chain(typed).chain(maybe).collect()
    }
}

/// A js/ts import specifier is both a use of the name and an import line, so
/// the two lists can hold one position twice. Keep one entry per position, at
/// the place of the first, tagged as the import when any of them was.
pub(crate) fn dedup_import_lines(locs: Vec<Location>) -> Vec<Location> {
    let mut at: std::collections::HashMap<(String, usize, usize), usize> = Default::default();
    let mut out: Vec<Location> = Vec::with_capacity(locs.len());
    for l in locs {
        match at.get(&(l.path.clone(), l.line, l.column)) {
            Some(&i) => {
                if l.kind == Some("import") {
                    out[i].kind = Some("import");
                }
            }
            None => {
                at.insert((l.path.clone(), l.line, l.column), out.len());
                out.push(l);
            }
        }
    }
    out
}
