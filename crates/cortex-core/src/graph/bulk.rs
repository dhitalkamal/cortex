//! whole-graph versions of `importers_in` and `possible_usages_in`: one pass
//! over the symbols fills a bucket per definition, instead of one scan per
//! definition.

use std::collections::{HashMap, HashSet};

use super::queries::imported_name;
use super::Graph;
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolRole};

type Buckets = HashMap<(FileId, usize), Vec<Symbol>>;

impl Graph {
    /// For every definition key (file, start byte), the imports `importers_in`
    /// returns for it, sorted by (file, start byte).
    pub fn importers_map(&self, index: &Index) -> Buckets {
        let mut out = Buckets::new();
        for imp in self.symbols().filter(|s| s.role == SymbolRole::Import) {
            let as_use = Symbol {
                role: SymbolRole::Ref,
                module: None,
                scope: None,
                ..imp.clone()
            };
            let name = imported_name(imp);
            // resolve may list a def twice: one entry per import
            let keys: HashSet<_> = index
                .resolve(&as_use)
                .iter()
                .filter(|d| d.name == name)
                .map(|d| (d.file, d.start_byte))
                .collect();
            for k in keys {
                out.entry(k).or_default().push(imp.clone());
            }
        }
        sorted(out)
    }

    /// For every definition key, the member uses `possible_usages_in`
    /// returns for it, sorted by (file, start byte).
    pub fn possible_usages_map(&self, index: &Index) -> Buckets {
        let mut out = Buckets::new();
        for r in self.symbols().filter(|s| s.role == SymbolRole::MemberRef) {
            let keys: HashSet<_> = index
                .member_targets(r)
                .possible
                .iter()
                .filter(|d| d.name == r.name)
                .map(|d| (d.file, d.start_byte))
                .collect();
            for k in keys {
                out.entry(k).or_default().push(r.clone());
            }
        }
        sorted(out)
    }
}

fn sorted(mut map: Buckets) -> Buckets {
    for v in map.values_mut() {
        v.sort_by_key(|s| (s.file, s.start_byte));
    }
    map
}
