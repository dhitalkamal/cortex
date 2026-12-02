//! Files that an import statement names, found through the engine's own
//! module-path resolution. A module imported only for its variables has no
//! def to hang a dependency edge on, so the import itself keeps it alive.

use std::collections::BTreeSet;

use cortex_core::index::Index;
use cortex_core::{FileId, Symbol};

use crate::agent::Agent;

pub(crate) fn imported_files(agent: &Agent, index: &Index) -> BTreeSet<FileId> {
    let mut out = BTreeSet::new();
    let mut py_modules: PyModules = None;
    for imp in agent.engine.graph().imports() {
        out.extend(index.import_files(&imp));
        if !is_python(agent, imp.file) {
            continue;
        }
        // the engine records only the first segment of `import a.b` and the
        // bound name of `from . import b as c`, so the named module (which
        // may be a submodule rather than a def) is read from the statement
        let Some(path) = python_module_path(&imp, &agent.source(imp.file)) else {
            continue;
        };
        out.extend(python_files_of(agent, index, &imp, &path, &mut py_modules));
    }
    out
}

pub(crate) fn is_python(agent: &Agent, file: FileId) -> bool {
    agent
        .engine
        .path_of(file)
        .is_some_and(|p| p.ends_with(".py"))
}

fn ends_with_segments(module: &[String], segs: &[&str]) -> bool {
    module.len() >= segs.len()
        && module[module.len() - segs.len()..]
            .iter()
            .zip(segs)
            .all(|(a, b)| a == b)
}

pub(crate) fn python_module_path(imp: &Symbol, src: &str) -> Option<String> {
    let before = src.get(..imp.start_byte)?.trim_end();
    // `x as y`: the symbol is the alias, the module sits before `as`
    let name = match before.strip_suffix(" as") {
        Some(head) => trailing_dotted(head.trim_end()),
        // `import a.b`: the symbol is `a`, the rest follows it
        None if imp.module.is_none() => leading_dotted(src.get(imp.start_byte..)?),
        None => imp.name.clone(),
    };
    if name.is_empty() {
        return None;
    }
    Some(match imp.module.as_deref() {
        None => name,
        Some(m) if m.ends_with('.') => format!("{m}{name}"),
        Some(m) => format!("{m}.{name}"),
    })
}

fn is_dotted(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '.'
}

fn leading_dotted(s: &str) -> String {
    s.chars().take_while(|c| is_dotted(*c)).collect()
}

fn trailing_dotted(s: &str) -> String {
    let n = s.chars().rev().take_while(|c| is_dotted(*c)).count();
    s.chars().skip(s.chars().count() - n).collect()
}

pub(crate) type PyModules = Option<Vec<(FileId, Vec<String>)>>;

/// Files a dotted python module path names, as seen from the import `imp`.
/// `modules` caches the module path of every python file across calls.
pub(crate) fn python_files_of(
    agent: &Agent,
    index: &Index,
    imp: &Symbol,
    path: &str,
    modules: &mut PyModules,
) -> Vec<FileId> {
    if path.starts_with('.') {
        let named = Symbol {
            module: Some(path.to_string()),
            ..imp.clone()
        };
        return index.import_files(&named).into_iter().collect();
    }
    // module paths carry the file's whole location, not a project
    // root, so an absolute name matches the tail of a path
    let mods = modules.get_or_insert_with(|| {
        agent
            .engine
            .open_files()
            .into_iter()
            .filter(|f| is_python(agent, *f))
            .map(|f| (f, index.module_path_of(f)))
            .collect()
    });
    let segs: Vec<&str> = path.split('.').collect();
    mods.iter()
        .filter(|(f, m)| *f != imp.file && ends_with_segments(m, &segs))
        .map(|(f, _)| *f)
        .collect()
}
