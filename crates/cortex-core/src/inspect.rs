use std::collections::{HashMap, HashSet};

use crate::graph::Graph;
use crate::index::Index;
use crate::lang::Lang;
use crate::types::{Diagnostic, FileId, Severity, Symbol, SymbolKind, SymbolRole};

/// All diagnostics for the current graph, ordered by file then position.
pub fn diagnostics(g: &Graph) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    per_symbol(g, &mut out);
    duplicate_defs(g, &mut out);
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
    g.lang_of(s.file).is_some_and(|l| l.is_builtin(&s.name))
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
            "Read" | "Write" | "BufRead" | "Seek" | "FromStr" | "StreamingIterator" | "Itertools"
        )
}

/// Per-symbol checks: unresolved references, unused definitions, and imports
/// that are either shadowed by a local definition or unused.
fn per_symbol(g: &Graph, out: &mut Vec<Diagnostic>) {
    // keyed by inline mod too: `use super::f` in `mod tests` is not a clash
    let module_defs: HashSet<(FileId, Option<usize>, &str)> = g
        .symbols()
        .filter(|s| s.role == SymbolRole::Def && s.scope.is_none())
        .map(|s| (s.file, s.inline_mod, s.name.as_str()))
        .collect();

    // resolve every reference once; the checks below read the reverse maps
    let index = Index::new(g);
    let res = index.resolve_all();

    for s in g.symbols() {
        match s.role {
            // a path-qualified ref (`Sev::Error`) or a quiet ref (a path head
            // like `std`, a plain identifier use) that matches nothing points
            // outside what cortex models, so it stays silent
            SymbolRole::Ref
                if res.is_unresolved(s) && !is_builtin(g, s) && s.module.is_none() && !s.quiet =>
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
                    && s.kind != SymbolKind::Binding
                    && !is_implicit_method(g, s)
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
                    && !s.attributed
                    && !is_entry_point(&s.name)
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
                if module_defs.contains(&(s.file, s.inline_mod, s.name.as_str())) =>
            {
                out.push(diag(
                    s,
                    Severity::Warning,
                    format!("import `{}` is shadowed by a local definition", s.name),
                ));
            }
            SymbolRole::Import
                if !res.import_is_used(s)
                    && !is_builtin(g, s)
                    && !is_plain_module_import(g, &index, s)
                    && !is_rust_reexport(g, s)
                    && !is_rust_method_trait(g, s)
                    && s.name != "*" =>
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

/// A method something outside the program's own call sites invokes: a python
/// dunder (the interpreter calls it), a pytest/unittest test or fixture hook,
/// a method of an object literal (a ts/js property any consumer reads, with
/// no class to key it by), or a rust method reached by an attribute or its trait.
fn is_implicit_method(g: &Graph, s: &Symbol) -> bool {
    if s.kind != SymbolKind::Method {
        return false;
    }
    match g.lang_of(s.file) {
        Some(Lang::Python) => {
            let n = s.name.as_str();
            (n.starts_with("__") && n.ends_with("__"))
                || n.starts_with("test_")
                || matches!(
                    n,
                    "setUp"
                        | "tearDown"
                        | "setUpClass"
                        | "tearDownClass"
                        | "setup_method"
                        | "teardown_method"
                        | "setup"
                        | "teardown"
                )
        }
        Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript) => s.container.is_none(),
        // rust: an attribute or a trait impl (`attributed`, see is_attributed)
        Some(Lang::Rust) => s.attributed,
        _ => false,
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

/// A conventional entry point or harness hook, never flagged unused even when
/// nothing in the program calls it directly.
fn is_entry_point(name: &str) -> bool {
    matches!(name, "main" | "init")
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
    let mut groups: HashMap<(FileId, Option<&str>, &str), Vec<&Symbol>> = HashMap::new();
    for s in g
        .symbols()
        .filter(|s| s.role == SymbolRole::Def && s.scope.is_none())
        .filter(|s| g.lang_of(s.file) == Some(Lang::Rust))
        // members of `impl Trait for X` repeat names across traits and
        // generic arguments (`impl From<A> for X`, `impl From<B> for X`)
        .filter(|s| !(s.attributed && s.container.is_some()))
    {
        groups
            .entry((s.file, s.container.as_deref(), s.name.as_str()))
            .or_default()
            .push(s);
    }
    for group in groups.values_mut() {
        if group.len() < 2 {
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
