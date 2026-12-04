//! Member uses (`receiver.name`): where each may point, given what is known
//! about the receiver.

use super::{family, Index};
use crate::lang::Lang;
use crate::types::{Symbol, SymbolKind};

/// The methods a member use reaches: `precise` when the receiver's type
/// pinned them, `possible` when only the method name matched.
pub(crate) struct MemberTargets<'g> {
    pub precise: Vec<&'g Symbol>,
    pub possible: Vec<&'g Symbol>,
}

/// The possible half of a member use's targets, without building the list
/// when it is every same-named member (a common name has many members and
/// many uses, so listing it per use is quadratic).
pub(crate) enum Possible<'g> {
    None,
    /// every member of the language named like the use
    All,
    These(Vec<&'g Symbol>),
}

impl<'g> Index<'g> {
    /// `member_targets` with the possible half in its cheap form.
    pub(crate) fn member_fanout(&self, m: &Symbol) -> (Vec<&'g Symbol>, Possible<'g>) {
        let lang = family(self.graph.lang_of(m.file));
        // a test parameter requests the fixtures of its name at or above it
        // in a conftest.py, or in its own file
        if m.module.as_deref() == Some(crate::python_refs::FIXTURE) {
            let dir = self.graph.dir_of(m.file);
            let precise = self
                .defs
                .get(&(lang, m.name.as_str()))
                .into_iter()
                .flatten()
                .copied()
                .filter(|d| d.module.as_deref() == Some(crate::python_refs::FIXTURE))
                .filter(|d| {
                    d.file == m.file
                        || (self.graph.is_conftest_file(d.file)
                            && dir.starts_with(self.graph.dir_of(d.file)))
                        || self.fixture_imported_into(m.file, d)
                })
                .collect();
            return (precise, Possible::None);
        }
        // a field use reaches fields only, and only when its type is known:
        // a guess would list every same-named field (`len`, `name`, `path`)
        let field_use = m.kind == SymbolKind::Field;
        let members = || {
            let pool = if field_use {
                &self.field_defs
            } else {
                &self.defs
            };
            pool.get(&(lang, m.name.as_str()))
                .into_iter()
                .flatten()
                .copied()
                .filter(move |d| field_use || is_member(d, lang))
        };
        // rust `let x = T::new()`: the initializer can name the receiver's type
        let init_ty = if lang == Some(Lang::Rust) {
            self.init_type(m)
        } else {
            None
        };
        if field_use && m.container.is_none() && init_ty.is_none() {
            // a field read in macro tokens off an unknown receiver may reach
            // any same-named field, as a possible use only
            if m.quiet {
                return (vec![], Possible::These(members().collect()));
            }
            return (vec![], Possible::None);
        }
        if lang == Some(Lang::Rust) && m.container.is_none() && init_ty.is_none() {
            let blanket = self.fn_item_members(m);
            if !blanket.is_empty() {
                return (blanket, Possible::None);
            }
        }
        // python `self.attr.m()`: the receiver's type is the attribute's
        // annotation, when the class declares one
        let attr_ty = m
            .module
            .as_deref()
            .and_then(|x| x.strip_prefix(crate::member_refs::ATTR_PREFIX))
            .and_then(|spec| self.py_attr_type(m, spec));
        let container = attr_ty
            .as_deref()
            .or(init_ty.as_deref())
            .or(m.container.as_deref());
        let Some(ty) = container.and_then(|c| self.project_type_name(c)) else {
            // a go package-qualified use reaches that package or nothing, never
            // a same-named method
            let possible = if lang == Some(Lang::Go) && self.go_import_of(m).is_some() {
                Possible::None
            } else {
                Possible::All
            };
            return (self.namespace_members(m, lang), possible);
        };
        let (mut exact, rest): (Vec<_>, Vec<_>) =
            members().partition(|d| d.container.as_deref() == Some(ty));
        if init_ty.as_deref() == Some(ty) && attr_ty.is_none() {
            self.narrow_init_to_visible(m, ty, &mut exact);
        }
        if field_use {
            self.narrow_to_enum(m, ty, &mut exact);
            self.narrow_to_visible_type(m, ty, &mut exact);
        }
        // python: no method of this name on the class itself, so a base
        // class may define it
        if exact.is_empty() && !field_use && lang == Some(Lang::Python) {
            if let Some(found) = self.py_inherited(m, ty) {
                return (
                    found,
                    Possible::These(self.py_narrow_to_subclasses(ty, rest)),
                );
            }
        }
        if !exact.is_empty() {
            if lang == Some(Lang::Rust) && !field_use {
                exact = super::inherent_first(exact);
            }
            let static_dispatch = matches!(lang, Some(Lang::Rust | Lang::Go));
            let possible = if static_dispatch {
                Possible::None
            } else if lang == Some(Lang::Python) {
                Possible::These(self.py_narrow_to_subclasses(ty, rest))
            } else {
                Possible::These(rest)
            };
            return (exact, possible);
        }
        let own_type = m.module.as_deref() == Some(crate::member_refs::SELF_RECEIVER);
        let project_type = self.defs.contains_key(&(lang, ty));
        if !own_type && !project_type && lang.is_some_and(|l| l.is_builtin(ty)) {
            return (vec![], Possible::None);
        }
        if field_use {
            return (vec![], Possible::None);
        }
        (vec![], Possible::All)
    }

    /// The type a member use's container names. A rust local typed through a
    /// path (`dir_entry::DirEntry`) is kept as written: its last segment when
    /// the head is part of the project, nothing when it is another crate's
    /// (`io::Error` must not reach a project `Error`).
    pub(super) fn project_type_name<'a>(&self, container: &'a str) -> Option<&'a str> {
        let Some((head, _)) = container.split_once("::") else {
            return Some(container);
        };
        let project = matches!(head, "crate" | "self" | "super")
            || self
                .modules
                .keys()
                .any(|path| path.iter().any(|seg| seg == head));
        project.then(|| container.rsplit("::").next().unwrap_or(container))
    }

    /// Variant fields are filed under the variant name, so same-named variants
    /// of different enums pool. A use written `Enum::Variant { f }` keeps the
    /// fields whose variant is declared in `Enum`. A field's variant is the
    /// last same-named variant def before it in its file. Nothing matching
    /// (an alias, a struct in a module) keeps all.
    fn narrow_to_enum(&self, m: &Symbol, ty: &str, exact: &mut Vec<&'g Symbol>) {
        let Some(qual) = crate::member_refs::qualifier(m.module.as_deref()) else {
            return;
        };
        if exact.len() < 2 {
            return;
        }
        let lang = family(self.graph.lang_of(m.file));
        let Some(variants) = self.variant_defs.get(&(lang, ty)) else {
            return;
        };
        let in_enum = |d: &Symbol| {
            variants
                .iter()
                .filter(|v| v.file == d.file && v.start_byte < d.start_byte)
                .max_by_key(|v| v.start_byte)
                .is_some_and(|v| v.container.as_deref() == Some(qual))
        };
        let keep: Vec<_> = exact.iter().copied().filter(|d| in_enum(d)).collect();
        if !keep.is_empty() {
            *exact = keep;
        }
    }

    /// Same-named types in different modules (ripgrep has eight private
    /// `Config`s) would pool their fields. Keep the fields of the type the use
    /// can see: resolve the type name as if written at the use, with the same
    /// scope and import rules as any reference. Nothing visible keeps all.
    fn narrow_to_visible_type(&self, m: &Symbol, ty: &str, exact: &mut Vec<&'g Symbol>) {
        let first = exact.first().map(|d| d.file);
        if exact.iter().all(|d| Some(d.file) == first) {
            return;
        }
        let probe = Symbol {
            name: ty.to_string(),
            role: crate::types::SymbolRole::Ref,
            file: m.file,
            start_byte: m.start_byte,
            end_byte: m.end_byte,
            scope: None,
            kind: SymbolKind::TypeRef,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: false,
            inline_mod: m.inline_mod,
            trait_impl: false,
        };
        let seen: Vec<_> = self
            .resolve(&probe)
            .into_iter()
            .filter(|d| matches!(d.kind, SymbolKind::Struct | SymbolKind::Enum))
            .map(|d| d.file)
            .collect();
        if seen.is_empty() {
            return;
        }
        exact.retain(|d| seen.contains(&d.file));
    }

    /// Where a member use `receiver.name` may point. A receiver whose type
    /// is known resolves to that type's method; for rust and go (static
    /// dispatch) that is the whole answer. Python and ts/js can override, so
    /// the same-named methods elsewhere stay possible. A receiver typed as a
    /// builtin (`Vec`, `str`) reaches no project method. Anything else could
    /// be any same-named method of the language.
    pub(crate) fn member_targets(&self, m: &Symbol) -> MemberTargets<'g> {
        let (precise, possible) = self.member_fanout(m);
        let possible = match possible {
            Possible::None => vec![],
            Possible::These(v) => v,
            Possible::All => {
                let lang = family(self.graph.lang_of(m.file));
                self.members_named(lang, &m.name).collect()
            }
        };
        MemberTargets { precise, possible }
    }

    /// Every member def of `lang` named `name`, in candidate order.
    pub(crate) fn members_named<'a>(
        &'a self,
        lang: Option<Lang>,
        name: &'a str,
    ) -> impl Iterator<Item = &'g Symbol> + 'a {
        self.defs
            .get(&(lang, name))
            .into_iter()
            .flatten()
            .copied()
            .filter(move |d| is_member(d, lang))
    }

    /// ts/js: the members of a namespace the receiver names (`Std.Props`,
    /// `util.make()`): non-method defs of that name whose container is the
    /// receiver. Same-named namespaces in other files merge.
    fn namespace_members(&self, m: &Symbol, lang: Option<Lang>) -> Vec<&'g Symbol> {
        let Some(recv) = crate::let_init::recv_name(m.module.as_deref()) else {
            return vec![];
        };
        if lang == Some(Lang::Go) {
            return self.go_package_members(m);
        }
        // rust: a value receiver, not a namespace (see `fn_item_members`)
        if lang == Some(Lang::Rust) {
            return vec![];
        }
        self.defs
            .get(&(lang, m.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|d| d.kind != crate::types::SymbolKind::Method)
            .filter(|d| d.container.as_deref() == Some(recv))
            .collect()
    }

    /// The import path a go member use's receiver names, if the receiver is an
    /// import of the file (a hash lookup, so cheap per use).
    fn go_import_of(&self, m: &Symbol) -> Option<&'g str> {
        let recv = crate::let_init::recv_name(m.module.as_deref())?;
        self.imports
            .get(&(m.file, recv))?
            .iter()
            .find_map(|i| i.module.as_deref())
    }

    /// go: `a.Fn` where `a` is an import of a loaded package names the
    /// top-level non-method defs called `Fn` in that package's directory.
    /// A receiver that is not an import (a local) or an import of a package
    /// outside the project resolves to nothing precise.
    fn go_package_members(&self, m: &Symbol) -> Vec<&'g Symbol> {
        let Some(imp) = self.go_import_of(m) else {
            return vec![];
        };
        let Some(files) = self
            .target_module(m.file, imp)
            .and_then(|t| self.modules.get(t.as_slice()))
        else {
            return vec![];
        };
        let Some(first) = files.first() else {
            return vec![];
        };
        let dir = self.graph.raw_dir_of(*first);
        self.defs
            .get(&(Some(Lang::Go), m.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|d| d.kind != SymbolKind::Method && d.scope.is_none())
            .filter(|d| d.container.is_none() && self.graph.raw_dir_of(d.file) == dir)
            .collect()
    }
}

/// Whether a definition can be the target of `receiver.name`: a method, or in
/// python and ts/js a class nested in a class body (`self.Custom()`).
pub(super) fn is_member(d: &Symbol, lang: Option<Lang>) -> bool {
    d.kind == SymbolKind::Method
        || (d.kind == SymbolKind::Class
            && d.container.is_some()
            && matches!(
                lang,
                Some(Lang::Python | Lang::TypeScript | Lang::JavaScript)
            ))
}
