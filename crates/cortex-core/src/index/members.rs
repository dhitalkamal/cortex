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

impl<'g> Index<'g> {
    /// Where a member use `receiver.name` may point. A receiver whose type
    /// is known resolves to that type's method; for rust and go (static
    /// dispatch) that is the whole answer. Python and ts/js can override, so
    /// the same-named methods elsewhere stay possible. A receiver typed as a
    /// builtin (`Vec`, `str`) reaches no project method. Anything else could
    /// be any same-named method of the language.
    pub(crate) fn member_targets(&self, m: &Symbol) -> MemberTargets<'g> {
        let lang = family(self.graph.lang_of(m.file));
        // a test parameter requests the fixtures of its name at or above it
        if m.module.as_deref() == Some(crate::python_refs::FIXTURE) {
            let dir = self.graph.dir_of(m.file);
            let precise = self
                .defs
                .get(&(lang, m.name.as_str()))
                .into_iter()
                .flatten()
                .copied()
                .filter(|d| d.module.as_deref() == Some(crate::python_refs::FIXTURE))
                .filter(|d| dir.starts_with(self.graph.dir_of(d.file)))
                .collect();
            return MemberTargets {
                precise,
                possible: vec![],
            };
        }
        let all: Vec<&'g Symbol> = self
            .defs
            .get(&(lang, m.name.as_str()))
            .map(|v| {
                v.iter()
                    .copied()
                    .filter(|d| is_member(d, lang))
                    .collect()
            })
            .unwrap_or_default();
        let none = MemberTargets {
            precise: vec![],
            possible: vec![],
        };
        let Some(ty) = m.container.as_deref() else {
            return MemberTargets {
                precise: self.namespace_members(m, lang),
                possible: all,
            };
        };
        let (exact, rest): (Vec<_>, Vec<_>) = all
            .iter()
            .copied()
            .partition(|d| d.container.as_deref() == Some(ty));
        if !exact.is_empty() {
            let static_dispatch = matches!(lang, Some(Lang::Rust | Lang::Go));
            return MemberTargets {
                precise: exact,
                possible: if static_dispatch { vec![] } else { rest },
            };
        }
        let own_type = m.module.as_deref() == Some(crate::member_refs::SELF_RECEIVER);
        let project_type = self.defs.contains_key(&(lang, ty));
        if !own_type && !project_type && lang.is_some_and(|l| l.is_builtin(ty)) {
            return none;
        }
        MemberTargets {
            precise: vec![],
            possible: all,
        }
    }

    /// ts/js: the members of a namespace the receiver names (`Std.Props`,
    /// `util.make()`): non-method defs of that name whose container is the
    /// receiver. Same-named namespaces in other files merge.
    fn namespace_members(&self, m: &Symbol, lang: Option<Lang>) -> Vec<&'g Symbol> {
        let Some(recv) = m
            .module
            .as_deref()
            .and_then(|x| x.strip_prefix(crate::member_refs::RECV_PREFIX))
        else {
            return vec![];
        };
        self.defs
            .get(&(lang, m.name.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|d| d.kind != crate::types::SymbolKind::Method)
            .filter(|d| d.container.as_deref() == Some(recv))
            .collect()
    }
}

/// Whether a definition can be the target of `receiver.name`: a method, or in
/// python and ts/js a class nested in a class body (`self.Custom()`).
fn is_member(d: &Symbol, lang: Option<Lang>) -> bool {
    d.kind == SymbolKind::Method
        || (d.kind == SymbolKind::Class
            && d.container.is_some()
            && matches!(lang, Some(Lang::Python | Lang::TypeScript | Lang::JavaScript)))
}
