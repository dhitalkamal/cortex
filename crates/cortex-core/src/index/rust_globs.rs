//! rust glob imports: a bare name reached through `use m::*` (a project
//! module, following re-exports) or `use E::*` (exactly E's variants).

use std::collections::HashSet;

use super::Index;
use crate::types::{Symbol, SymbolKind};

impl<'g> Index<'g> {
    /// A rust name with no named import, looked up through the file's glob
    /// imports of project modules: that module's defs (following re-exports),
    /// else its own imports of the name (`use serde_json::Value` in the parent
    /// of a `use super::*`).
    pub(super) fn resolve_via_globs(
        &self,
        reference: &Symbol,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let name = reference.name.as_str();
        let mut out = Vec::new();
        let mut opaque = Vec::new();
        let lang = super::family(self.graph.lang_of(reference.file));
        for glob in self
            .imports
            .get(&(reference.file, "*"))
            .into_iter()
            .flatten()
        {
            // a glob in a block (`fn f() { use E::*; .. }`) reaches that block only
            if glob
                .scope
                .is_some_and(|(lo, hi)| reference.start_byte < lo || reference.start_byte >= hi)
            {
                continue;
            }
            // a glob inside an inline `mod x { .. }` is that module's own
            if glob.inline_mod.is_some() && glob.inline_mod != reference.inline_mod {
                continue;
            }
            let files = glob
                .module
                .as_deref()
                .and_then(|m| self.qualified_target(reference.file, m))
                .and_then(|t| self.modules.get(t.as_slice()));
            let Some(files) = files else {
                // `use E::*` (a CamelCase last segment; a lowercase one is a
                // crate or module) brings E's variants. A project enum gives
                // exactly its variants, so it never claims a name it lacks
                // (prelude `Ok`); an enum outside the project stays opaque.
                let Some(ty) = glob
                    .module
                    .as_deref()
                    .and_then(|m| m.rsplit("::").next())
                    .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
                else {
                    continue;
                };
                let variants = self.glob_variants(reference, lang, ty);
                if !variants.is_empty() {
                    out.extend(variants);
                } else if !self.is_project_enum(lang, ty) {
                    opaque.push(*glob);
                }
                continue;
            };
            let found = self.defs_through_reexports(files, name, candidates, &mut HashSet::new());
            if found.is_empty() {
                let own: Vec<&Symbol> = files
                    .iter()
                    .flat_map(|f| self.imports.get(&(*f, name)).into_iter().flatten())
                    .copied()
                    .collect();
                if own.is_empty() {
                    // `use super::*` also brings what the parent itself
                    // glob-imports, private or not
                    out.extend(self.through_parent_globs(files, name, candidates));
                } else {
                    out.extend(own);
                }
            } else {
                out.extend(found);
            }
        }
        if out.is_empty() {
            return opaque;
        }
        // two globs can reach one def
        let mut seen = HashSet::new();
        out.retain(|d| seen.insert((d.file, d.start_byte)));
        out
    }
    /// Defs of `name` reached through the glob imports written in `files`.
    fn through_parent_globs(
        &self,
        files: &[crate::types::FileId],
        name: &str,
        candidates: &[&'g Symbol],
    ) -> Vec<&'g Symbol> {
        let mut seen: HashSet<crate::types::FileId> = files.iter().copied().collect();
        let mut out = Vec::new();
        for &f in files {
            for glob in self.imports.get(&(f, "*")).into_iter().flatten() {
                if glob.inline_mod.is_some() {
                    continue;
                }
                let next = glob
                    .module
                    .as_deref()
                    .and_then(|m| self.qualified_target(f, m))
                    .and_then(|t| self.modules.get(t.as_slice()));
                if let Some(next) = next {
                    out.extend(self.defs_through_reexports(next, name, candidates, &mut seen));
                }
            }
        }
        out
    }

    /// The variants named like `reference` of the project enum `ty`. Several
    /// enums may share the name: keep the one the reference sees.
    pub(super) fn glob_variants(
        &self,
        reference: &Symbol,
        lang: Option<crate::lang::Lang>,
        ty: &str,
    ) -> Vec<&'g Symbol> {
        let of_enum: Vec<&'g Symbol> = self
            .variant_defs
            .get(&(lang, reference.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|v| v.container.as_deref() == Some(ty))
            .collect();
        let first = of_enum.first().map(|v| v.file);
        if of_enum.iter().all(|v| Some(v.file) == first) {
            return of_enum;
        }
        let seen = self.type_files_at(reference.file, reference.start_byte, ty);
        let narrowed: Vec<&'g Symbol> = of_enum
            .iter()
            .copied()
            .filter(|v| seen.contains(&v.file))
            .collect();
        if narrowed.is_empty() {
            of_enum
        } else {
            narrowed
        }
    }
    /// Whether the project defines an enum named `ty`.
    fn is_project_enum(&self, lang: Option<crate::lang::Lang>, ty: &str) -> bool {
        self.defs
            .get(&(lang, ty))
            .into_iter()
            .flatten()
            .any(|d| d.kind == SymbolKind::Enum)
    }

    /// A named import of an enum variant (`use self::Mode::{Auto, Always}`,
    /// `use crate::m::Mode::Never`): the variant it names, when the path's
    /// last segment is a project enum that has it. Aliases (`as`) are not
    /// followed, their original name is not kept.
    pub(super) fn imported_variant(&self, reference: &Symbol, import: &Symbol) -> Vec<&'g Symbol> {
        if import.quiet {
            return vec![];
        }
        let Some(ty) = import
            .module
            .as_deref()
            .and_then(|m| m.rsplit("::").next())
            .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
        else {
            return vec![];
        };
        let lang = super::family(self.graph.lang_of(reference.file));
        self.glob_variants(reference, lang, ty)
    }
}
