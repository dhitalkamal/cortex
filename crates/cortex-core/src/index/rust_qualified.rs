//! rust path-qualified resolution: `crate::a::f`, `a::f` through a `use` or
//! a child module, `pub use` re-exports, and `Type::assoc` calls.

use std::collections::HashSet;

use super::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl<'g> Index<'g> {
    /// A rust path-qualified reference: the module-level defs named like it in
    /// the files whose module path the qualifier points at.
    pub(super) fn resolve_qualified(
        &self,
        reference: &Symbol,
        prefix: &str,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let peeled = inline_mod_prefix(reference, prefix);
        let prefix = peeled.as_deref().unwrap_or(prefix);
        let found = match self
            .qualified_target(reference.file, prefix)
            .and_then(|t| self.modules.get(t.as_slice()))
        {
            Some(files) => {
                // a library and a binary share the crate root key
                let files = self.module_path_files(reference.file, prefix, files.clone());
                self.defs_through_reexports(
                    &files,
                    &reference.name,
                    candidates,
                    &mut HashSet::new(),
                )
            }
            None => vec![],
        };
        if !found.is_empty() {
            return found;
        }
        // a path headed by a type parameter names a bound's member, never a
        // concrete type that happens to share the last segment's name
        let bound = self.resolve_via_bound(reference, prefix, candidates);
        if !bound.is_empty() {
            return bound;
        }
        let typed = self.resolve_type_qualified(reference, prefix, candidates);
        self.keep_own_impl(reference, typed)
    }

    /// `T::make()` / `S::Error::error_io`: the path starts at a type parameter
    /// in scope, so the member (or the associated type's member) is one a
    /// trait bound promises. Any trait member of that name is what it can mean.
    fn resolve_via_bound(
        &self,
        reference: &Symbol,
        prefix: &str,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let head = prefix.split("::").next().unwrap_or(prefix);
        let in_scope = |d: &&Symbol| {
            d.kind == SymbolKind::Binding
                && d.scope
                    .is_some_and(|(lo, hi)| reference.start_byte >= lo && reference.start_byte < hi)
        };
        let Some(param) = self
            .file_defs
            .get(&(reference.file, head))
            .and_then(|v| v.iter().copied().find(in_scope))
        else {
            return vec![];
        };
        let members: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| {
                d.container.as_deref().is_some_and(|c| {
                    self.defs
                        .get(&(Some(crate::lang::Lang::Rust), c))
                        .is_some_and(|v| v.iter().any(|t| t.kind == SymbolKind::Trait))
                })
            })
            .collect();
        // an associated type is the bound trait's own: keep the traits the
        // param's item names (its bounds), resolved, so a same-named trait
        // elsewhere or an outside bound (`S: serde::Serializer`) gets none
        if !members.iter().any(|d| d.kind == SymbolKind::TypeAlias) {
            return members;
        }
        let Some((lo, hi)) = param.scope else {
            return members;
        };
        let named: Vec<&Symbol> = self
            .graph
            .symbols_of(reference.file)
            .filter(|s| s.role == SymbolRole::Ref && s.start_byte >= lo && s.start_byte < hi)
            .filter(|s| {
                members
                    .iter()
                    .any(|d| d.container.as_deref() == Some(&s.name))
            })
            .flat_map(|s| self.resolve(s))
            .filter(|t| t.kind == SymbolKind::Trait)
            .collect();
        members
            .into_iter()
            .filter(|d| {
                d.kind != SymbolKind::TypeAlias
                    || named.iter().any(|t| {
                        t.file == d.file && Some(t.name.as_str()) == d.container.as_deref()
                    })
            })
            .collect()
    }

    /// `Config::new` / `crate::cfg::Config::new`: the last qualifier segment is
    /// a type, so match methods on that container. The type's module (written in
    /// the path, or from `use ...::Config`) narrows the files when known.
    fn resolve_type_qualified(
        &self,
        reference: &Symbol,
        prefix: &str,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let (file, reference_byte) = (reference.file, reference.start_byte);
        let (module, ty) = match prefix.rsplit_once("::") {
            Some((m, t)) => (Some(m.to_string()), t),
            None => (None, prefix),
        };
        let methods: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| d.container.as_deref() == Some(ty))
            .collect();
        // `use crate::cfg::Config` records module `crate::cfg`, the type's home
        let module = module.or_else(|| self.imports.get(&(file, ty))?.first()?.module.clone());
        let files = module
            .and_then(|m| self.qualified_target(file, &m))
            .and_then(|t| self.modules.get(t.as_slice()));
        if let Some(files) = files {
            let narrowed: Vec<&Symbol> = methods
                .iter()
                .copied()
                .filter(|d| files.contains(&d.file))
                .collect();
            if !narrowed.is_empty() {
                return narrowed;
            }
            // the module only re-exports the type (`grep::regex::X` where
            // grep_regex's root does `pub use crate::matcher::X`): follow the
            // re-export to the type, and keep the members in its file
            if methods.len() > 1 {
                let types: &[&Symbol] = self
                    .defs
                    .get(&(Some(crate::lang::Lang::Rust), ty))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let homes: Vec<FileId> = self
                    .defs_through_reexports(files, ty, types, &mut HashSet::new())
                    .iter()
                    .map(|d| d.file)
                    .collect();
                let narrowed: Vec<&Symbol> = methods
                    .iter()
                    .copied()
                    .filter(|d| homes.contains(&d.file))
                    .collect();
                if !narrowed.is_empty() {
                    return narrowed;
                }
            }
        }
        // the module did not hold the type (a crate root that only re-exports
        // it, ripgrep's two RegexMatcherBuilders): resolve the type name as
        // written at the use, through imports and re-exports, and keep the
        // members of the type it lands on
        if methods.len() > 1 {
            let seen = self.type_files_at(file, reference_byte, ty);
            if !seen.is_empty() {
                let narrowed: Vec<&Symbol> = methods
                    .iter()
                    .copied()
                    .filter(|d| seen.contains(&d.file))
                    .collect();
                if !narrowed.is_empty() {
                    return narrowed;
                }
            }
        }
        methods
    }

    /// The files of the type definitions `ty` names at a byte of `file`.
    pub(super) fn type_files_at(&self, file: FileId, byte: usize, ty: &str) -> Vec<FileId> {
        let probe = Symbol {
            name: ty.to_string(),
            role: crate::types::SymbolRole::Ref,
            file,
            start_byte: byte,
            end_byte: byte,
            scope: None,
            kind: SymbolKind::TypeRef,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        };
        self.resolve(&probe)
            .into_iter()
            .filter(|d| {
                matches!(
                    d.kind,
                    SymbolKind::Struct
                        | SymbolKind::Enum
                        | SymbolKind::Trait
                        | SymbolKind::TypeAlias
                )
            })
            .map(|d| d.file)
            .collect()
    }

    /// Module-level defs of `name` in `files`; when a file has none, follow its
    /// own `use ...::name` (a re-export) to the module that does. `seen` stops
    /// re-export cycles.
    pub(super) fn defs_through_reexports(
        &self,
        files: &[FileId],
        name: &str,
        candidates: &[&'g Symbol],
        seen: &mut HashSet<FileId>,
    ) -> Vec<&'g Symbol> {
        let found: Vec<&Symbol> = candidates
            .iter()
            .copied()
            .filter(|d| d.scope.is_none() && files.contains(&d.file))
            .collect();
        if !found.is_empty() {
            return found;
        }
        let mut out = Vec::new();
        for &f in files {
            if !seen.insert(f) {
                continue;
            }
            for imp in self.imports.get(&(f, name)).into_iter().flatten() {
                let next = imp
                    .module
                    .as_deref()
                    .and_then(|base| self.qualified_target(f, base))
                    .and_then(|t| self.modules.get(t.as_slice()));
                if let Some(next) = next {
                    out.extend(self.defs_through_reexports(next, name, candidates, seen));
                }
            }
            // `pub use self::m::*;` re-exports every public item of `m`
            for glob in self.imports.get(&(f, "*")).into_iter().flatten() {
                if !glob.exported {
                    continue;
                }
                let next = glob
                    .module
                    .as_deref()
                    .and_then(|base| self.qualified_target(f, base))
                    .and_then(|t| self.modules.get(t.as_slice()));
                if let Some(next) = next {
                    out.extend(self.defs_through_reexports(next, name, candidates, seen));
                }
            }
        }
        out
    }

    /// Whether the files a name is looked up in (or the modules they
    /// re-export it from) hold an item-level macro call or a glob import, which
    /// can define the name without us seeing a definition.
    pub(super) fn chain_is_opaque(
        &self,
        files: &[FileId],
        name: &str,
        seen: &mut HashSet<FileId>,
    ) -> bool {
        files.iter().any(|&f| {
            if !seen.insert(f) {
                return false;
            }
            if self.imports.contains_key(&(f, "*")) || self.imports.contains_key(&(f, "!")) {
                return true;
            }
            self.imports
                .get(&(f, name))
                .into_iter()
                .flatten()
                .any(|imp| {
                    imp.module
                        .as_deref()
                        .and_then(|base| self.qualified_target(f, base))
                        .and_then(|t| self.modules.get(t.as_slice()))
                        .is_some_and(|next| self.chain_is_opaque(next, name, seen))
                })
        })
    }

    /// The loaded module a rust path qualifier names. A bare head segment
    /// (`a::b`) is tried as a module brought in by `use x::a;`, then as a child
    /// of the current module, then from the crate root.
    pub(super) fn qualified_target(&self, file: FileId, prefix: &str) -> Option<Vec<String>> {
        let (head, rest) = match prefix.split_once("::") {
            Some((h, r)) => (h, Some(r)),
            None => (prefix, None),
        };
        if !matches!(head, "crate" | "self" | "super") {
            let mut tries = Vec::new();
            for imp in self.imports.get(&(file, head)).into_iter().flatten() {
                if let Some(base) = imp.module.as_deref() {
                    tries.push(match rest {
                        Some(r) => format!("{base}::{head}::{r}"),
                        None => format!("{base}::{head}"),
                    });
                }
            }
            tries.push(format!("self::{prefix}"));
            for t in tries {
                let target = self.target_module(file, &t);
                if target
                    .as_ref()
                    .is_some_and(|t| self.modules.contains_key(t.as_slice()))
                {
                    return target;
                }
            }
        }
        self.target_module(file, prefix)
    }

    /// The imports among `imports` that name a loaded module (`use
    /// crate::symbols;`), so a `symbols::f()` path through them counts.
    pub(super) fn imports_of_modules(
        &self,
        file: FileId,
        imports: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        imports
            .iter()
            .copied()
            .filter(|imp| {
                let Some(base) = imp.module.as_deref() else {
                    return false;
                };
                self.qualified_target(file, &format!("{base}::{}", imp.name))
                    .is_some_and(|t| self.modules.contains_key(t.as_slice()))
            })
            .collect()
    }
}

/// Inside an inline `mod tests { .. }`, the first `super` names the file's own
/// module, not its parent: `super::f` becomes `self::f`. `None` when the
/// reference is not in an inline mod or the path does not start with `super`.
fn inline_mod_prefix(reference: &Symbol, prefix: &str) -> Option<String> {
    reference.inline_mod?;
    if prefix == "super" {
        return Some("self".to_string());
    }
    let rest = prefix.strip_prefix("super::")?;
    Some(if rest == "super" || rest.starts_with("super::") {
        rest.to_string()
    } else {
        format!("self::{rest}")
    })
}
