//! Type lookups the inferencer leans on: a function's declared return type,
//! a field's declared type, and whether a bare name is a constructor.

use super::infer_wrap::canon_type;
use super::Engine;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The declared type of field `name` on type `ty`, auto-deref'd, for a
    /// read at `byte`. Several same-named types may declare it (ripgrep has
    /// eight `Config`s): only those visible from the read count, then the one
    /// in the read's own file wins, else all must agree, else no answer.
    pub(super) fn field_type(
        &self,
        file: FileId,
        byte: usize,
        ty: &str,
        name: &str,
    ) -> Option<String> {
        let mut types: Vec<(FileId, Option<String>)> = Vec::new();
        let fields = self
            .graph
            .methods_of(ty)
            .into_iter()
            .filter(|d| d.kind == SymbolKind::Field && d.name == name)
            .collect();
        for d in self.narrow_to_visible(file, byte, ty, fields) {
            let st = self.files.get(&d.file)?;
            let decl = st
                .tree
                .root_node()
                .descendant_for_byte_range(d.start_byte, d.start_byte)
                .and_then(|n| n.parent())
                .filter(|p| p.kind() == "field_declaration");
            let declared = decl
                .and_then(|p| p.child_by_field_name("type"))
                .and_then(|t| {
                    let text = st.rope.byte_slice(t.byte_range()).to_string();
                    canon_type(&text, &|h| self.is_project_path_head(h))
                });
            types.push((d.file, declared));
        }
        if let Some((_, t)) = types.iter().find(|(f, _)| *f == file) {
            return t.clone();
        }
        let first = types.first()?.1.clone();
        types.iter().all(|(_, t)| *t == first).then_some(first)?
    }
    /// The type `ty`, named at `byte` in `file`, with project type aliases
    /// followed to their target (`type Assignment<'a> = Binding<'a, Expr>`).
    /// `None` when the name is an alias that cannot be followed safely: it
    /// resolves ambiguously, or points outside the project. Without this a
    /// same-named struct elsewhere would answer for the alias.
    pub(super) fn through_alias(&self, file: FileId, byte: usize, ty: &str) -> Option<String> {
        let (mut file, mut byte, mut ty) = (file, byte, ty.to_string());
        for _ in 0..4 {
            let probe = Symbol {
                name: ty.clone(),
                role: SymbolRole::Ref,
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
            // one def can come back twice through glob imports
            let mut defs = self.graph.resolve(&probe);
            let mut seen = std::collections::HashSet::new();
            defs.retain(|d| seen.insert((d.file, d.start_byte)));
            if !defs.iter().any(|d| d.kind == SymbolKind::TypeAlias) {
                return Some(ty);
            }
            let [alias] = defs.as_slice() else {
                return None;
            };
            let st = self.files.get(&alias.file)?;
            let item = st
                .tree
                .root_node()
                .descendant_for_byte_range(alias.start_byte, alias.start_byte)?
                .parent()
                .filter(|p| p.kind() == "type_item")?;
            let rhs = item.child_by_field_name("type")?;
            let text = st.rope.byte_slice(rhs.byte_range()).to_string();
            let name = canon_type(&text, &|h| self.is_project_path_head(h))?;
            (file, byte, ty) = (alias.file, rhs.start_byte(), name);
        }
        None
    }
    /// Whether a path head names something in this project: `crate`,
    /// `self`, `super`, or a module somewhere in the project's module tree.
    pub(super) fn is_project_path_head(&self, head: &str) -> bool {
        matches!(head, "crate" | "self" | "super")
            || self
                .graph
                .modules()
                .any(|(_, path)| path.iter().any(|seg| seg == head))
    }
    /// A call to a bare name that is not a typed function may be a constructor:
    /// if a type/class of that name exists in the same language, the call's type
    /// is that name. Covers Python `Config()` and any language's `Type()` form.
    pub(super) fn constructor_type(&self, file: FileId, name: &str) -> Option<String> {
        let lang = self.files.get(&file)?.lang;
        let is_type = self.graph.definitions().into_iter().any(|d| {
            d.name == name
                && matches!(
                    d.kind,
                    SymbolKind::Class
                        | SymbolKind::Struct
                        | SymbolKind::Enum
                        | SymbolKind::Interface
                        | SymbolKind::TypeAlias
                )
                && self.files.get(&d.file).map(|s| s.lang) == Some(lang)
        });
        is_type.then(|| name.to_string())
    }
    /// The declared return type of the function/method named `name`, gathered
    /// across all same-language files. When `container` is given, a member of
    /// that type is preferred; otherwise any same-named function is a fallback.
    pub(super) fn return_type(
        &self,
        file: FileId,
        container: Option<&str>,
        name: &str,
    ) -> Option<String> {
        let state = self.files.get(&file)?;
        let lang = state.lang;
        let ls = self.langs.get(&lang)?;
        // files walk in id order, and both picks keep the first hit, so the
        // answer is the same on every load
        let mut exact = None;
        let mut by_name = None;
        for (fid, st) in self.files.iter().filter(|(_, s)| s.lang == lang) {
            for (cont, n, ret) in self.file_returns(*fid, st, ls).iter() {
                let (cont, ret) = (cont.clone(), ret.clone());
                if n != name {
                    continue;
                }
                // `-> Self` means the type whose impl declares the function
                let ret = match (ret.as_str(), &cont) {
                    ("Self", Some(c)) => c.clone(),
                    // wrapped returns (`Result<Self, E>`) carry their layers
                    _ if ret.contains('<') || ret.starts_with('(') => {
                        let text = match &cont {
                            Some(c) => replace_self(&ret, c),
                            None => ret.clone(),
                        };
                        match canon_type(&text, &|h| self.is_project_path_head(h)) {
                            Some(t) => t,
                            None => continue,
                        }
                    }
                    _ => ret,
                };
                if exact.is_none() && cont.as_deref() == container {
                    exact = Some(ret.clone());
                }
                // a caller that names a type (`Arc::new`, `recv.m()`) may fall
                // back to a free function (`util::make()` names a module), but
                // never to a member of some other type
                if container.is_none() || cont.is_none() {
                    by_name.get_or_insert(ret);
                }
            }
        }
        exact.or(by_name)
    }
}

/// `Self` as a whole word replaced by the impl's type name.
fn replace_self(text: &str, ty: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("Self") {
        let before = rest[..i].chars().next_back();
        let after = rest[i + 4..].chars().next();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        out.push_str(&rest[..i]);
        out.push_str(if word(before) || word(after) {
            "Self"
        } else {
            ty
        });
        rest = &rest[i + 4..];
    }
    out.push_str(rest);
    out
}
