//! whole-program resolution: resolve every reference once and fold the results
//! into the reverse maps (`Resolution`) the diagnostics and queries read.

use std::collections::{HashMap, HashSet};

use super::fxmap::{FastMap, FastSet};
use super::members::Possible;
use super::{Index, Resolution};
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl<'g> Index<'g> {
    /// Resolve every reference once and fold the results into reverse maps.
    pub fn resolve_all(&self) -> Resolution<'g> {
        let mut res = Resolution {
            usages: FastMap::default(),
            possible: FastMap::default(),
            unresolved: FastSet::default(),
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
            // a reference resolves to a handful of defs: a list beats a set
            let mut seen: Vec<(FileId, usize)> = Vec::new();
            for d in resolved {
                let key = (d.file, d.start_byte);
                if !seen.contains(&key) {
                    seen.push(key);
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
                } else if d.kind == SymbolKind::Variant && !at_import_site {
                    // rust: `use self::E::V` in E's own file; the bare `V`
                    // reached the variant through that import
                    for imp in self
                        .imports
                        .get(&(r.file, r.name.as_str()))
                        .into_iter()
                        .flatten()
                        .filter(|imp| imports_from_enum(imp, d))
                    {
                        res.used_imports.insert((imp.file, imp.start_byte));
                    }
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
        self.add_dynamic_edges(&mut res);
        self.add_module_uses(&mut res.usages);
        self.mark_path_head_imports(&mut res.used_imports);
        // a use whose receiver says nothing may reach every same-named
        // member: count those per name and spread the count over the members
        // once, instead of listing each use under each member
        let mut by_name: HashMap<(Option<Lang>, &str), usize> = HashMap::new();
        for m in self
            .graph
            .symbols()
            .filter(|s| s.role == SymbolRole::MemberRef)
        {
            let (precise, possible) = self.member_fanout(m);
            for d in precise {
                if d.file != m.file {
                    res.depends_on.entry(m.file).or_default().insert(d.file);
                    res.depended_by.entry(d.file).or_default().insert(m.file);
                }
                res.usages
                    .entry((d.file, d.start_byte))
                    .or_default()
                    .push(m);
            }
            match possible {
                Possible::None => {}
                Possible::All => {
                    let lang = super::family(self.graph.lang_of(m.file));
                    *by_name.entry((lang, m.name.as_str())).or_default() += 1;
                }
                Possible::These(list) => {
                    for d in list {
                        *res.possible.entry((d.file, d.start_byte)).or_default() += 1;
                    }
                }
            }
        }
        for ((lang, name), n) in by_name {
            for d in self.members_named(lang, name) {
                *res.possible.entry((d.file, d.start_byte)).or_default() += n;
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

    /// How many member uses (`x.name`) may reach a method because the
    /// receiver's type is unknown. Not part of `usages_of`, which stays exact.
    pub fn possible_count(&self, def: &Symbol) -> usize {
        self.possible
            .get(&(def.file, def.start_byte))
            .copied()
            .unwrap_or(0)
    }

    /// Exact plus possible uses: what an outline count and unused-method
    /// detection should look at.
    pub fn use_count(&self, def: &Symbol) -> usize {
        self.usage_count(def) + self.possible_count(def)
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

/// Whether `import` names `variant` through its enum: `use ..::E::V` where E
/// is the variant's container.
pub(crate) fn imports_from_enum(import: &Symbol, variant: &Symbol) -> bool {
    import.name == variant.name
        && import.module.as_deref().and_then(|m| m.rsplit("::").next())
            == variant.container.as_deref()
}
