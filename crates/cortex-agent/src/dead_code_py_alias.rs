//! Python alias uses: `db.init_app(x)` after `from . import db`, and
//! `_is_prepared(r)` after `from ._types import is_prepared as _is_prepared`.
//! The engine binds these to the import, not the def, so the def looks
//! unused. Here each alias is resolved to its module file and the textual
//! uses of the alias count as uses of the top-level def of that name.
//! Matching is by text, so a mention in a comment also counts: over-reading
//! uses only hides a dead def, never reports a live one.

use cortex_core::{FileId, Symbol};

use crate::dead_code_imports::{is_python, python_files_of, python_module_path, PyModules};
use crate::dead_code_reach::{key, Graph, Scan};

impl Scan<'_, '_> {
    pub(crate) fn link_python_aliases(&self, defs: &[Symbol], g: &mut Graph) {
        let mut modules: PyModules = None;
        for imp in self.agent.engine.graph().imports() {
            if !is_python(self.agent, imp.file) {
                continue;
            }
            let src = self.agent.source(imp.file);
            let Some(path) = python_module_path(&imp, &src) else {
                continue;
            };
            // `from . import db` / `import a.b as c`: alias names a module
            let whole = python_files_of(self.agent, self.index, &imp, &path, &mut modules);
            for (at, attr) in alias_attrs(&src, &imp) {
                self.use_top_def(defs, g, &whole, &attr, imp.file, at);
            }
            // `from m import name as alias`: alias names a def of m
            let (parent, name) = split_path(&path);
            let owners = python_files_of(self.agent, self.index, &imp, &parent, &mut modules);
            for at in alias_uses(&src, &imp) {
                self.use_top_def(defs, g, &owners, name, imp.file, at);
            }
        }
    }

    pub(crate) fn use_top_def(
        &self,
        defs: &[Symbol],
        g: &mut Graph,
        files: &[FileId],
        name: &str,
        from: FileId,
        at: usize,
    ) {
        for d in defs.iter().filter(|d| {
            files.contains(&d.file) && d.name == name && d.scope.is_none() && d.container.is_none()
        }) {
            if g.nodes.contains(&key(d)) {
                self.record_use(g, key(d), from, at);
            }
        }
    }
}

// "._types.x" -> ("._types", "x"); ".db" -> (".", "db"); "pkg.db" -> ("pkg", "db");
// "os" -> ("", "os"): no parent module. Leading dots are ASCII, so slicing
// at `dots` is always a char boundary.
fn split_path(path: &str) -> (String, &str) {
    let dots = path.len() - path.trim_start_matches('.').len();
    match path[dots..].rsplit_once('.') {
        Some((head, tail)) => (format!("{}{head}", &path[..dots]), tail),
        None => (path[..dots].to_string(), &path[dots..]),
    }
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

// byte offsets where the alias stands alone as a name (not `x.alias`, not
// part of a longer word) other than its own import statement
pub(crate) fn alias_uses(src: &str, imp: &Symbol) -> Vec<usize> {
    src.match_indices(imp.name.as_str())
        .map(|(i, _)| i)
        .filter(|&i| {
            i != imp.start_byte
                && !src[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| is_ident(c) || c == '.')
                && !src[i + imp.name.len()..]
                    .chars()
                    .next()
                    .is_some_and(is_ident)
        })
        .collect()
}

// (offset, attr) for every `alias.attr`
fn alias_attrs(src: &str, imp: &Symbol) -> Vec<(usize, String)> {
    alias_uses(src, imp)
        .into_iter()
        .filter_map(|i| {
            let rest = src[i + imp.name.len()..].strip_prefix('.')?;
            let attr: String = rest.chars().take_while(|c| is_ident(*c)).collect();
            (!attr.is_empty()).then_some((i, attr))
        })
        .collect()
}
