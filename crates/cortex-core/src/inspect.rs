use std::collections::{HashMap, HashSet};

use crate::graph::Graph;
use crate::index::Index;
use crate::lang::Lang;
use crate::rust_inspect::{is_primitive, is_type_path, rust_include_files, rust_unchecked_files};
use crate::types::{Diagnostic, FileId, Severity, Symbol, SymbolKind, SymbolRole};

/// All diagnostics for the current graph, ordered by file then position.
pub fn diagnostics(g: &Graph) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    per_symbol(g, &mut out);
    duplicate_defs(g, &mut out);
    let skipped = rust_unchecked_files(g);
    out.retain(|d| !skipped.contains(&d.file));
    out.sort_by(|a, b| a.file.cmp(&b.file).then(a.start_byte.cmp(&b.start_byte)));
    out
}

fn diag(s: &Symbol, severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        file: s.file,
        start_byte: s.start_byte,
        end_byte: s.end_byte,
        severity,
        message,
    }
}

fn is_builtin(g: &Graph, s: &Symbol) -> bool {
    g.lang_of(s.file).is_some_and(|l| {
        l.is_builtin(&s.name)
            || (matches!(l, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
                && g.is_test_global(s.file, &s.name))
    })
}

fn is_js_like(g: &Graph, s: &Symbol) -> bool {
    matches!(
        g.lang_of(s.file),
        Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
    )
}

/// js/ts: a leading underscore marks a name as intentionally unused (the
/// eslint `no-unused-vars` convention, e.g. `type _a = Expect<..>` checks).
fn is_underscore_ignored(g: &Graph, s: &Symbol) -> bool {
    is_js_like(g, s) && s.name.starts_with('_')
}

/// A typescript/javascript scoped def that is not unused just because nothing
/// in its own file mentions it: an exported one (a namespace member), or a
/// constructor, which `new` reaches without naming it.
fn is_ts_exempt_scoped(g: &Graph, s: &Symbol) -> bool {
    is_js_like(g, s) && (s.exported || (s.kind == SymbolKind::Method && s.name == "constructor"))
}

/// A rust `pub use` re-export exists for other modules to reach through, so
/// it is not reported unused from its own file.
fn is_rust_reexport(g: &Graph, s: &Symbol) -> bool {
    s.exported && g.lang_of(s.file) == Some(crate::lang::Lang::Rust)
}

/// A rust trait import that only brings methods into scope (`use
/// std::io::Write;` for `out.write_all(..)`). Telling those uses apart needs
/// types, so the common method traits are never reported unused.
fn is_rust_method_trait(g: &Graph, s: &Symbol) -> bool {
    g.lang_of(s.file) == Some(Lang::Rust)
        && matches!(
            s.name.as_str(),
            "Read"
                | "Write"
                | "BufRead"
                | "Seek"
                | "FromStr"
                | "StreamingIterator"
                | "Itertools"
                | "Future"
                | "IntoFuture"
                | "Stream"
                | "Service"
        )
        // `std::error::Error` for `.source()`; other `Error`s are types
        || (s.name == "Error"
            && s.module.as_deref().is_some_and(|m| m.ends_with("error")))
}

/// What decides whether an unused rust import could be a trait used only
/// through method syntax, which needs types to see.
struct TraitHints<'g> {
    /// trait definitions in the project
    traits: HashSet<&'g str>,
    /// (module, name) of every rust import some reference actually uses
    named: HashSet<(Option<&'g str>, &'g str)>,
    /// rust files with a method call or a `Type::f()` call: an outside trait
    /// imported there may be what makes the call compile
    calls: HashSet<FileId>,
}

impl<'g> TraitHints<'g> {
    fn new(g: &'g Graph, res: &crate::index::Resolution) -> Self {
        let mut hints = TraitHints {
            traits: HashSet::new(),
            named: HashSet::new(),
            calls: HashSet::new(),
        };
        for s in g
            .symbols()
            .filter(|s| g.lang_of(s.file) == Some(Lang::Rust))
        {
            match s.role {
                SymbolRole::Def if s.kind == SymbolKind::Trait => {
                    hints.traits.insert(s.name.as_str());
                }
                SymbolRole::Import if res.import_is_used(s) => {
                    hints.named.insert((s.module.as_deref(), s.name.as_str()));
                }
                SymbolRole::MemberRef => {
                    hints.calls.insert(s.file);
                }
                // `Time::zero()`: a call whose qualifier is a type
                SymbolRole::Ref
                    if s.kind == SymbolKind::CallRef
                        && s.module.as_deref().is_some_and(is_type_path) =>
                {
                    hints.calls.insert(s.file);
                }
                _ => {}
            }
        }
        hints
    }

    /// Whether the import may be a method-only trait. `Ext` is the extension
    /// trait naming convention; a project trait is known by definition; an
    /// outside CamelCase item that no file in the whole program ever uses by
    /// name can only be reached through methods (checked only in
    /// whole-program mode, where "no file uses it" is a closed-world fact).
    fn may_be_method_trait(&self, g: &Graph, index: &Index, s: &Symbol) -> bool {
        let name = s.name.as_str();
        if g.lang_of(s.file) != Some(Lang::Rust) {
            return false;
        }
        if name.len() > 3 && name.ends_with("Ext") || self.traits.contains(name) {
            return true;
        }
        if !name.starts_with(|c: char| c.is_ascii_uppercase()) || index.import_targets_project(s) {
            return false;
        }
        self.calls.contains(&s.file)
            || g.is_whole_program() && !self.named.contains(&(s.module.as_deref(), name))
    }
}

/// `use std::str;` brings a module that shares its name with a primitive type;
/// the type is what the code usually means, so the import cannot be judged.
fn is_primitive_named(g: &Graph, s: &Symbol) -> bool {
    g.lang_of(s.file) == Some(Lang::Rust) && is_primitive(&s.name)
}

/// A rust name starting with `_` is intentionally unused: rustc never warns.
fn is_underscore_item(g: &Graph, s: &Symbol) -> bool {
    s.name.starts_with('_') && g.lang_of(s.file) == Some(Lang::Rust)
}

/// Per-symbol checks: unresolved references, unused definitions, and imports
/// that are either shadowed by a local definition or unused.
fn per_symbol(g: &Graph, out: &mut Vec<Diagnostic>) {
    // keyed by inline mod too: `use super::f` in `mod tests` is not a clash
    let module_defs: HashSet<(FileId, Option<usize>, &str)> = g
        .symbols()
        // a `mod x;` lives in the module namespace, a value import `x` does not clash
        .filter(|s| {
            s.role == SymbolRole::Def
                && s.scope.is_none()
                && s.container.is_none()
                // an object-literal method is a property, not a module name
                && s.kind != SymbolKind::Method
                && s.kind != SymbolKind::Module
        })
        .map(|s| (s.file, s.inline_mod, s.name.as_str()))
        .collect();
    // ts/js declaration merging: `interface X` next to `export const X` is
    // one exported declaration, even though only the const carries `export`
    let exported_names: HashSet<(FileId, &str)> = g
        .symbols()
        .filter(|s| s.role == SymbolRole::Def && s.exported && is_js_like(g, s))
        .map(|s| (s.file, s.name.as_str()))
        .collect();

    // resolve every reference once; the checks below read the reverse maps
    let index = Index::new(g);
    let res = index.resolve_all();
    let hints = TraitHints::new(g, &res);
    let includes = rust_include_files(g);
    // rust names a file invokes as a macro (`json!`): a macro lives in its own
    // namespace, so a local value of that name (`fn json`) cannot clash with it
    let macro_only: HashSet<(FileId, &str)> = g
        .symbols()
        .filter(|s| s.role == SymbolRole::Ref && s.attributed)
        .filter(|s| g.lang_of(s.file) == Some(Lang::Rust))
        .map(|s| (s.file, s.name.as_str()))
        .collect();

    for s in g.symbols() {
        match s.role {
            // a path-qualified ref (`Sev::Error`) or a quiet ref (a path head
            // like `std`, a plain identifier use) that matches nothing points
            // outside what cortex models, so it stays silent
            SymbolRole::Ref
                if res.is_unresolved(s)
                    && !is_builtin(g, s)
                    && s.module.is_none()
                    && !s.quiet
                    && !includes.contains(&s.file) =>
            {
                let what = if s.kind == SymbolKind::TypeRef {
                    "type"
                } else {
                    "reference"
                };
                out.push(diag(
                    s,
                    Severity::Error,
                    format!("unresolved {what} `{}`", s.name),
                ));
            }
            // A scoped (nested/local) definition nobody uses.
            SymbolRole::Def
                if s.scope.is_some()
                    && !is_underscore_item(g, s)
                    && s.kind != SymbolKind::Binding
                    // fields of a local struct: rustc reports dead fields with
                    // full type information, a name-based guess would not
                    && !s.kind.is_navigation_only()
                    && !is_ts_exempt_scoped(g, s)
                    && !is_underscore_ignored(g, s)
                    && !s.attributed
                    && res.use_count(s) == 0 =>
            {
                out.push(diag(
                    s,
                    Severity::Warning,
                    format!("unused {} `{}`", s.kind.label(), s.name),
                ));
            }
            // A top-level definition nobody uses - only sound in whole-program
            // mode (a closed world). Restricted to private, un-attributed free
            // functions and types: exported items are API, attributed/entry-point
            // items may be reached by a harness, and methods may satisfy a
            // trait/interface and be called dynamically; so may any other impl
            // member, like `type Item = u8` in `impl Iterator for ..`.
            SymbolRole::Def
                if g.is_whole_program()
                    && s.scope.is_none()
                    && !s.exported
                    && !exported_names.contains(&(s.file, s.name.as_str()))
                    && !s.attributed
                    && !is_entry_point(&s.name)
                    && !is_underscore_item(g, s)
                    && !is_underscore_ignored(g, s)
                    && s.container.is_none()
                    && flaggable_toplevel(s.kind)
                    && res.usage_count(s) == 0 =>
            {
                out.push(diag(
                    s,
                    Severity::Warning,
                    format!("unused {} `{}`", s.kind.label(), s.name),
                ));
            }
            SymbolRole::Import
                if s.scope.is_none()
                    && module_defs.contains(&(s.file, s.inline_mod, s.name.as_str()))
                    && !macro_only.contains(&(s.file, s.name.as_str())) =>
            {
                out.push(diag(
                    s,
                    Severity::Warning,
                    format!("import `{}` is shadowed by a local definition", s.name),
                ));
            }
            SymbolRole::Import
                if !res.import_is_used(s)
                    && !includes.contains(&s.file)
                    && !s.attributed
                    && !is_builtin(g, s)
                    && !is_underscore_ignored(g, s)
                    && !is_primitive_named(g, s)
                    && !is_plain_module_import(g, &index, s)
                    && !is_python_reexport(g, s)
                    && !is_rust_reexport(g, s)
                    && !is_rust_method_trait(g, s)
                    && !hints.may_be_method_trait(g, &index, s)
                    && s.name != "*"
                    && s.name != "!"
                    && s.name != crate::ts_dynamic::MARKER =>
            {
                out.push(diag(
                    s,
                    Severity::Warning,
                    format!("unused import `{}`", s.name),
                ));
            }
            _ => {}
        }
    }
}

/// A python import that binds a name from outside the project: `import x` /
/// `import x as y` (a module that may be imported for side effects) or
/// `from m import x` where `m` is not a loaded file. Never reported as unused,
/// since nothing in the project can show whether the name is needed. TS/TSX
/// imports bind locally too but are reported: a named import is a plain
/// binding, so an unreferenced one is dead even when the module is external.
fn is_plain_module_import(g: &Graph, index: &Index, s: &Symbol) -> bool {
    g.lang_of(s.file) == Some(Lang::Python)
        && (s.module.is_none() || !index.import_targets_project(s))
}

/// A python dunder import (`__version__`, `__author__`): package metadata that
/// tools read by name, usually re-exported from `__init__.py`.
fn is_python_reexport(g: &Graph, s: &Symbol) -> bool {
    g.lang_of(s.file) == Some(Lang::Python)
        && s.name.len() > 4
        && s.name.starts_with("__")
        && s.name.ends_with("__")
}

/// A conventional entry point or harness hook, never flagged unused even when
/// nothing in the program calls it directly.
fn is_entry_point(name: &str) -> bool {
    matches!(name, "main" | "init")
}

/// Why a definition with no visible uses is still not dead: something outside
/// the graph reaches it. `None` for an ordinary definition.
pub(crate) fn reach_note(g: &Graph, s: &Symbol) -> Option<&'static str> {
    let lang = g.lang_of(s.file)?;
    let top = s.container.is_none() && s.scope.is_none();
    let go_entry = lang == Lang::Go
        && top
        && ["Test", "Benchmark", "Example", "Fuzz"]
            .iter()
            .any(|p| s.name.starts_with(p));
    if is_entry_point(&s.name) && s.container.is_none() || go_entry {
        return Some("entry point");
    }
    if lang == Lang::Python && top && s.name.starts_with("test_") {
        return Some("test");
    }
    // a rust `mod x;` is always compiled, whatever reaches its items
    if lang == Lang::Rust && s.kind == SymbolKind::Module && !s.attributed {
        return Some("declared");
    }
    // go: only an exported method name can satisfy an interface declared in
    // another package, whatever the receiver type's visibility
    if lang == Lang::Go
        && g.is_whole_program()
        && s.kind == SymbolKind::Method
        && s.name.starts_with(char::is_uppercase)
    {
        return Some(if g.declares_iface_method(&s.name) {
            "interface"
        } else {
            "exported"
        });
    }
    if !s.attributed {
        // public API of a whole program: callers may live outside the project
        let api = g.is_whole_program()
            && s.exported
            && if top {
                flaggable_toplevel(s.kind)
            } else if is_ts_namespace_member(lang, s) {
                // an exported namespace member or `declare` augmentation
                flaggable_toplevel(s.kind)
            } else {
                s.kind == SymbolKind::Method && container_is_exported(g, s, lang)
            };
        return api.then_some("exported");
    }
    Some(match lang {
        Lang::Python if s.name.starts_with("__") && s.name.ends_with("__") => "hook",
        Lang::Python if s.name.starts_with("test") => "test",
        Lang::Python if s.container.is_some() => "decorated or override",
        Lang::Python => "decorated",
        _ => "attribute",
    })
}

/// A ts/js export that is not at the top level of its file: a member of an
/// exported namespace, or something declared under `declare`.
fn is_ts_namespace_member(lang: Lang, s: &Symbol) -> bool {
    matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
        && s.scope.is_some()
        && s.kind != SymbolKind::Method
}

/// Whether the type a method belongs to is public API too. The name decides
/// for go and python; rust needs the type's own `pub`, ts/js already fold the
/// class's `export` into the method's exported bit.
fn container_is_exported(g: &Graph, s: &Symbol, lang: Lang) -> bool {
    let Some(ty) = s.container.as_deref() else {
        return false;
    };
    match lang {
        Lang::Go => ty.starts_with(char::is_uppercase),
        Lang::Python => !ty.starts_with('_'),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => true,
        Lang::Rust => g
            .symbols_of(s.file)
            .any(|t| t.role == SymbolRole::Def && t.scope.is_none() && t.name == ty && t.exported),
        _ => false,
    }
}

/// Kinds safe to report as unused at the top level: free functions and types.
/// Methods are excluded (they may satisfy a trait/interface, called dynamically).
fn flaggable_toplevel(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Function
            | SymbolKind::Const
            | SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Class
            | SymbolKind::Interface
            | SymbolKind::TypeAlias
    )
}

/// Two module-level items with the same name and container in one file are a
/// redefinition. Rust-only for now: it is an unambiguous compile error there,
/// whereas Python/JS permit redefinition (later wins).
fn duplicate_defs(g: &Graph, out: &mut Vec<Diagnostic>) {
    type Key<'a> = (FileId, Option<usize>, bool, Option<&'a str>, &'a str);
    let mut groups: HashMap<Key, Vec<&Symbol>> = HashMap::new();
    for s in g
        .symbols()
        .filter(|s| s.role == SymbolRole::Def && s.scope.is_none())
        .filter(|s| g.lang_of(s.file) == Some(Lang::Rust))
        // members of `impl Trait for X` repeat names across traits and
        // generic arguments (`impl From<A> for X`, `impl From<B> for X`)
        .filter(|s| !(s.attributed && s.container.is_some()))
        // fields: a same-named method is another namespace, and variant or
        // struct names repeat within a file (axum has a struct and an enum
        // variant both named InvalidUtf8InPathParam); rustc reports real
        // duplicate fields itself
        .filter(|s| s.kind != SymbolKind::Field)
    {
        groups
            .entry((
                s.file,
                s.inline_mod,
                s.kind == SymbolKind::Module,
                s.container.as_deref(),
                s.name.as_str(),
            ))
            .or_default()
            .push(s);
    }
    for group in groups.values_mut() {
        // an attribute may be `#[cfg(..)]`: platform twins (`cfg(unix)` /
        // `cfg(windows)`) share a name and only one exists per build
        if group.len() < 2 || group.iter().any(|s| s.attributed) {
            continue;
        }
        group.sort_by_key(|s| s.start_byte);
        for s in group.iter().skip(1) {
            out.push(diag(
                s,
                Severity::Error,
                format!("duplicate definition `{}`", s.name),
            ));
        }
    }
}
