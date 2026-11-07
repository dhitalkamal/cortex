//! Incoming call hierarchy: the defs whose body uses `name`. Exact uses come
//! from the graph; member calls whose receiver type the index could not pin
//! (`self.x()` in a class the index did not narrow) get the same inferred-type
//! resolution callees uses. Only member uses named like the def are tried, so
//! the cost follows the name's fan-out, not the project size.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::Engine;
use crate::hierarchy::enclosing_def_name;
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// Most member uses of one name that callers will run type inference on.
const MAX_INFERRED_USES: usize = 64;
const INFERENCE_BUDGET: Duration = Duration::from_millis(250);

impl Engine {
    /// Incoming call hierarchy: definitions that call `name`.
    pub fn callers(&self, file: FileId, name: &str) -> Vec<Symbol> {
        self.callers_at(file, name, None)
    }

    /// `callers` for the def named `name` on 1-based `line`, or the best
    /// callable def of that name when no line is given.
    pub fn callers_at(&self, file: FileId, name: &str, line: Option<usize>) -> Vec<Symbol> {
        let Some(def) = self.call_def(file, name, line) else {
            return vec![];
        };
        let index = Index::new(&self.graph);
        let mut uses = self.graph.usages_in(&index, &def);
        if matches!(def.kind, SymbolKind::Method | SymbolKind::Function) {
            let have: HashSet<(FileId, usize)> =
                uses.iter().map(|u| (u.file, u.start_byte)).collect();
            let reaches_def = |t: &Symbol| t.file == def.file && t.start_byte == def.start_byte;
            let mut cands: Vec<&Symbol> = self
                .graph
                .symbols()
                .filter(|r| {
                    r.role == SymbolRole::MemberRef
                        && r.name == def.name
                        && r.kind != SymbolKind::Field
                        && !have.contains(&(r.file, r.start_byte))
                })
                .collect();
            // each inference re-queries its file, so a name with thousands of
            // member uses (`json`, `get`) is capped: the def's own file goes
            // first, then position order
            cands.sort_by_key(|r| (r.file != def.file, r.file, r.start_byte));
            cands.truncate(MAX_INFERRED_USES);
            // some receivers chain through many files and cost 100ms each, so
            // inference also stops at a wall-clock budget
            let started = Instant::now();
            for r in cands {
                if started.elapsed() > INFERENCE_BUDGET {
                    break;
                }
                if index.member_targets(r).precise.is_empty()
                    && self
                        .resolve_method_call(r.file, r.start_byte)
                        .iter()
                        .any(reaches_def)
                {
                    uses.push(r.clone());
                }
            }
            uses.sort_by_key(|u| (u.file, u.start_byte));
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for u in uses {
            let Some(tree) = self.tree_of(u.file) else {
                continue;
            };
            let Some((start, end)) = enclosing_def_name(tree, u.start_byte) else {
                continue;
            };
            let caller = match self.graph.symbol_at(u.file, start) {
                Some(s) if s.role == SymbolRole::Def => s.clone(),
                // `#private` and 'string' method names carry no graph def
                _ => self.name_only_def(u.file, start, end),
            };
            if seen.insert((caller.file, caller.start_byte)) {
                out.push(caller);
            }
        }
        out
    }

    /// A method def built from its name node, for names the graph does not
    /// index (`#p() {}`, `'a-b'() {}`). Not added to the graph, so these
    /// never show up as unused.
    fn name_only_def(&self, file: FileId, start: usize, end: usize) -> Symbol {
        let name = self
            .files
            .get(&file)
            .map(|f| f.rope.byte_slice(start..end).to_string())
            .unwrap_or_default();
        Symbol {
            name: name.trim_matches(['\'', '"']).to_string(),
            role: SymbolRole::Def,
            file,
            start_byte: start,
            end_byte: end,
            scope: None,
            kind: SymbolKind::Method,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: false,
            inline_mod: None,
            trait_impl: false,
        }
    }
}
