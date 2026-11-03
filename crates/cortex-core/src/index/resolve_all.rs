//! whole-program resolution: resolve every reference once and fold the results
//! into the reverse maps (`Resolution`) the diagnostics and queries read.

use std::collections::{HashMap, HashSet};

use super::{Index, Resolution};
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl<'g> Index<'g> {
    /// Resolve every reference once and fold the results into reverse maps.
    pub fn resolve_all(&self) -> Resolution<'g> {
        let mut res = Resolution {
            usages: HashMap::new(),
            possible: HashMap::new(),
            unresolved: HashSet::new(),
            used_imports: HashSet::new(),
            depends_on: HashMap::new(),
            depended_by: HashMap::new(),
        };
        for r in self.graph.symbols().filter(|s| s.role == SymbolRole::Ref) {
            let resolved = self.resolve(r);
            if resolved.is_empty() {
                res.unresolved.insert(r as *const Symbol);
                continue;
            }
            // ts/js capture an import's name as both an import and a ref at the
            // same node; that ref is the declaration itself, not a use
            let at_import_site = self
                .imports
                .get(&(r.file, r.name.as_str()))
                .is_some_and(|v| v.iter().any(|i| i.start_byte == r.start_byte));
            let mut seen: HashSet<(FileId, usize)> = HashSet::new();
            for d in resolved {
                if seen.insert((d.file, d.start_byte)) {
                    res.usages
                        .entry((d.file, d.start_byte))
                        .or_default()
                        .push(r);
                }
                if d.file != r.file {
                    // reached through a glob, the import itself is in the
                    // other file (`use super::*` over the parent's imports)
                    if d.role == SymbolRole::Import {
                        res.used_imports.insert((d.file, d.start_byte));
                    }
                    // a cross-file hit marks every import of the name used
                    if !at_import_site {
                        for imp in self
                            .imports
                            .get(&(r.file, r.name.as_str()))
                            .into_iter()
                            .flatten()
                        {
                            res.used_imports.insert((imp.file, imp.start_byte));
                        }
                    }
                    res.depends_on.entry(r.file).or_default().insert(d.file);
                    res.depended_by.entry(d.file).or_default().insert(r.file);
                } else if d.role == SymbolRole::Def
                    && d.kind == SymbolKind::Binding
                    && self.graph.lang_of(d.file) == Some(Lang::Python)
                {
                    // python: `from m import x as cls` inside the function that
                    // also assigns `cls` rebinds that local, so reading it uses
                    // the import
                    if let Some((lo, hi)) = d.scope {
                        for imp in self
                            .imports
                            .get(&(r.file, r.name.as_str()))
                            .into_iter()
                            .flatten()
                            .filter(|i| i.start_byte >= lo && i.start_byte < hi)
                        {
                            res.used_imports.insert((imp.file, imp.start_byte));
                        }
                    }
                } else if d.role == SymbolRole::Def
                    && d.scope.is_none()
                    && d.inline_mod.is_some()
                    && self.graph.lang_of(d.file) == Some(Lang::Python)
                {
                    // python: a def in an `if`/`try` branch only rebinds the
                    // name there, so a read may still reach the module-level
                    // import of that name
                    for imp in self
                        .imports
                        .get(&(r.file, r.name.as_str()))
                        .into_iter()
                        .flatten()
                        .filter(|i| i.inline_mod != d.inline_mod)
                    {
                        res.used_imports.insert((imp.file, imp.start_byte));
                    }
                } else if d.role == SymbolRole::Import && !at_import_site {
                    res.used_imports.insert((d.file, d.start_byte));
                } else if r.inline_mod.is_some() && d.inline_mod != r.inline_mod {
                    // rust: an outer item is only visible inside an inline `mod`
                    // through that mod's own `use super::f`, so that use is used
                    for imp in self
                        .imports
                        .get(&(r.file, r.name.as_str()))
                        .into_iter()
                        .flatten()
                        .filter(|imp| imp.inline_mod == r.inline_mod)
                    {
                        res.used_imports.insert((imp.file, imp.start_byte));
                    }
                }
            }
        }
        self.add_module_uses(&mut res.usages);
        self.mark_path_head_imports(&mut res.used_imports);
        for m in self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::MemberRef)
        {
            let t = self.member_targets(m);
            for d in t.precise {
                res.usages
                    .entry((d.file, d.start_byte))
                    .or_default()
                    .push(m);
            }
            for d in t.possible {
                res.possible
                    .entry((d.file, d.start_byte))
                    .or_default()
                    .push(m);
            }
        }
        res
    }
}

impl Resolution<'_> {
    /// References that resolve to a definition, in graph symbol order.
    pub fn usages_of(&self, def: &Symbol) -> &[&Symbol] {
        self.usages
            .get(&(def.file, def.start_byte))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Number of references resolving to a definition.
    pub fn usage_count(&self, def: &Symbol) -> usize {
        self.usages_of(def).len()
    }

    /// Member uses (`x.name`) that may reach a method because the receiver's
    /// type is unknown. Not part of `usages_of`, which stays exact.
    pub fn possible_usages_of(&self, def: &Symbol) -> &[&Symbol] {
        self.possible
            .get(&(def.file, def.start_byte))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Exact plus possible uses: what an outline count and unused-method
    /// detection should look at.
    pub fn use_count(&self, def: &Symbol) -> usize {
        self.usage_count(def) + self.possible_usages_of(def).len()
    }

    /// Whether a reference resolved to nothing.
    pub fn is_unresolved(&self, reference: &Symbol) -> bool {
        self.unresolved.contains(&(reference as *const Symbol))
    }

    /// Whether some reference in the import's file resolves through it.
    pub fn import_is_used(&self, import: &Symbol) -> bool {
        self.used_imports
            .contains(&(import.file, import.start_byte))
    }

    /// Files `file` depends on, sorted.
    pub fn dependencies_of(&self, file: FileId) -> Vec<FileId> {
        self.depends_on
            .get(&file)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Files that depend on `file`, sorted.
    pub fn dependents_of(&self, file: FileId) -> Vec<FileId> {
        self.depended_by
            .get(&file)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }
}
