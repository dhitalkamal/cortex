//! rust `let x = <init>`: the type a receiver's initializer marker names.
//! The marker (see `let_init`) only says what was called; this reads the
//! callee's declared return type from the graph and keeps the answer when
//! every definition of it agrees on one project type.

use std::collections::HashMap;

use super::Index;
use crate::lang::Lang;
use crate::let_init::{parse_init, InitSpec};
use crate::types::{Symbol, SymbolKind, SymbolRole};

/// (container, fn name) -> distinct trimmed return texts over all files.
pub(super) type ReturnTable = HashMap<(Option<String>, String), Vec<String>>;

impl Index<'_> {
    /// The project type a rust member use's receiver was initialized as, when
    /// its `init:` marker pins one. None leaves the receiver untyped.
    pub(crate) fn init_type(&self, m: &Symbol) -> Option<String> {
        if m.container.is_some() {
            return None;
        }
        let spec = parse_init(m.module.as_deref())?;
        let ty = match spec.kind {
            's' => self.struct_literal_type(&spec)?,
            'a' => self.assoc_call_type(&spec)?,
            'f' => self.free_call_type(m, &spec)?,
            _ => return None,
        };
        if !self.is_project_adt(&ty) {
            return None;
        }
        if self.adt_count(&ty) > 1 && self.visible_adt(m, &ty).is_none() {
            return None;
        }
        Some(ty)
    }

    /// With several types named `ty`, an init-typed receiver reaches only the
    /// one the use can see: keep the methods declared in its file.
    pub(super) fn narrow_init_to_visible(&self, m: &Symbol, ty: &str, exact: &mut Vec<&Symbol>) {
        if self.adt_count(ty) < 2 {
            return;
        }
        if let Some(def) = self.visible_adt(m, ty) {
            exact.retain(|d| d.file == def.file);
        }
    }

    fn adt_count(&self, ty: &str) -> usize {
        self.defs
            .get(&(Some(Lang::Rust), ty))
            .into_iter()
            .flatten()
            .filter(|d| matches!(d.kind, SymbolKind::Struct | SymbolKind::Enum))
            .count()
    }

    /// The one struct or enum `ty` names when written at the use.
    fn visible_adt(&self, m: &Symbol, ty: &str) -> Option<&Symbol> {
        let probe = Symbol {
            name: ty.to_string(),
            role: SymbolRole::Ref,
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
        let mut seen = self
            .resolve(&probe)
            .into_iter()
            .filter(|d| matches!(d.kind, SymbolKind::Struct | SymbolKind::Enum));
        let one = seen.next()?;
        seen.next().is_none().then_some(one)
    }

    fn struct_literal_type(&self, spec: &InitSpec) -> Option<String> {
        if !spec.layers.is_empty() {
            return None;
        }
        self.project_type_name(&spec.path).map(str::to_string)
    }

    fn assoc_call_type(&self, spec: &InitSpec) -> Option<String> {
        let (ty_path, f) = spec.path.rsplit_once("::")?;
        let ty = self.project_type_name(ty_path)?;
        if !self.is_project_adt(ty) {
            return None;
        }
        let key = (Some(ty.to_string()), f.to_string());
        let got = self.agreed_return(&key, &spec.layers, Some(ty))?;
        (got == ty).then_some(got)
    }

    fn free_call_type(&self, m: &Symbol, spec: &InitSpec) -> Option<String> {
        let mut fns = self
            .defs
            .get(&(Some(Lang::Rust), spec.path.as_str()))
            .into_iter()
            .flatten()
            .filter(|d| d.kind == SymbolKind::Function && d.container.is_none());
        let only = fns.next()?;
        if fns.next().is_some() || !self.bare_name_is(m, &spec.path, only) {
            return None;
        }
        self.agreed_return(&(None, spec.path.clone()), &spec.layers, None)
    }

    /// Whether the bare fn name at the use resolves to exactly `def`: an import
    /// of the same name from outside the project resolves to nothing here, so
    /// the project fn is not what the use calls.
    fn bare_name_is(&self, m: &Symbol, name: &str, def: &Symbol) -> bool {
        let probe = Symbol {
            name: name.to_string(),
            role: SymbolRole::Ref,
            file: m.file,
            start_byte: m.start_byte,
            end_byte: m.start_byte,
            scope: None,
            kind: SymbolKind::Reference,
            module: None,
            container: None,
            exported: false,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        };
        let got = self.resolve(&probe);
        if got.len() != 1 || !std::ptr::eq(got[0], def) {
            return false;
        }
        self.imports
            .get(&(m.file, name))
            .into_iter()
            .flatten()
            .all(|imp| {
                imp.module
                    .as_deref()
                    .is_some_and(|p| self.is_project_path(p))
            })
    }

    /// The one type every return text of `key` classifies to.
    fn agreed_return(
        &self,
        key: &(Option<String>, String),
        layers: &str,
        own: Option<&str>,
    ) -> Option<String> {
        let table = self.memo.returns.get_or_init(|| self.build_returns());
        let mut types = table
            .get(key)?
            .iter()
            .map(|r| classify(r, layers, own, &|p| self.is_project_path(p)));
        let first = types.next()??;
        types
            .all(|t| t.as_deref() == Some(first.as_str()))
            .then_some(first)
    }

    fn build_returns(&self) -> ReturnTable {
        let mut table = ReturnTable::new();
        for (_, rows) in self.graph.rust_returns_all() {
            for (container, name, ret) in rows {
                let texts = table.entry((container.clone(), name.clone())).or_default();
                let ret = ret.trim().to_string();
                if !texts.contains(&ret) {
                    texts.push(ret);
                }
            }
        }
        table
    }

    /// Whether a module path starts at the crate, a relative root or a
    /// project module, rather than at an outside crate.
    fn is_project_path(&self, path: &str) -> bool {
        let head = path.split("::").next().unwrap_or(path);
        matches!(head, "crate" | "self" | "super")
            || self.modules.keys().any(|m| m.iter().any(|seg| seg == head))
    }

    fn is_project_adt(&self, ty: &str) -> bool {
        self.defs
            .get(&(Some(Lang::Rust), ty))
            .into_iter()
            .flatten()
            .any(|d| matches!(d.kind, SymbolKind::Struct | SymbolKind::Enum))
    }
}

/// The type a return text gives a receiver with `layers` unwrap steps:
/// the plain type with none, the first argument of `Result`/`Option` with
/// one. `Self` becomes `own` (None where it has no meaning). A path of
/// several segments counts only when `project_path` accepts it.
fn classify(
    ret: &str,
    layers: &str,
    own: Option<&str>,
    project_path: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let text: String = ret.chars().filter(|c| !c.is_whitespace()).collect();
    let named = match layers.chars().count() {
        0 => text.as_str(),
        1 => {
            let (head, args) = split_generic(&text)?;
            if !matches!(head.rsplit("::").next()?, "Result" | "Option") {
                return None;
            }
            first_arg(args?)
        }
        _ => return None,
    };
    let (head, _) = split_generic(named)?;
    let name = head.rsplit("::").next()?;
    if head == "Self" {
        return own.map(str::to_string);
    }
    // a longer path only names a project type when it starts in the project
    if head.contains("::") && !project_path(head) {
        return None;
    }
    Some(name.to_string())
}

/// `Head<args>` into (`Head`, args); None when the head is not a plain path.
fn split_generic(t: &str) -> Option<(&str, Option<&str>)> {
    let (head, args) = match t.split_once('<') {
        Some((h, rest)) => (h, Some(rest.strip_suffix('>')?)),
        None => (t, None),
    };
    let plain = !head.is_empty()
        && head
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == ':')
        && !head.starts_with(':')
        && !head.ends_with(':');
    plain.then_some((head, args))
}

/// The text before the first top-level comma.
fn first_arg(args: &str) -> &str {
    let mut depth = 0i32;
    for (i, c) in args.char_indices() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => return &args[..i],
            _ => {}
        }
    }
    args
}
