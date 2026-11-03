//! rust `#[path = "x.rs"] mod name;`: the file x.rs (relative to the declaring
//! file's directory) is module `declaring::name`, whatever its own path says.

use std::collections::HashMap;

use crate::graph::Graph;
use crate::lang::Lang;
use crate::types::{FileId, SymbolKind, SymbolRole};

/// The module path of each rust file under a crate root: the directory of a
/// `lib.rs` or `main.rs`, whatever it is called (`src`, `crates/core`). The
/// nearest root above a file wins, so each crate in a workspace has its own.
/// Files under no root keep the path-derived module path.
fn crate_root_paths(graph: &Graph) -> HashMap<FileId, Vec<String>> {
    let rust: Vec<(FileId, &str)> = graph
        .raw_paths()
        .filter(|(f, _)| graph.lang_of(**f) == Some(Lang::Rust))
        .map(|(f, p)| (*f, p.as_str()))
        .collect();
    let roots: Vec<&str> = rust
        .iter()
        .filter_map(|(_, p)| match p.rsplit_once('/') {
            Some((dir, "lib.rs" | "main.rs")) => Some(dir),
            None if matches!(*p, "lib.rs" | "main.rs") => Some(""),
            _ => None,
        })
        .collect();
    let mut out = HashMap::new();
    for (file, path) in rust {
        let root = roots
            .iter()
            .filter(|r| r.is_empty() || path.strip_prefix(**r).is_some_and(|t| t.starts_with('/')))
            .max_by_key(|r| r.len());
        if let Some(root) = root {
            let rel = path[root.len()..].trim_start_matches('/');
            out.insert(file, crate::module::module_path(rel));
        }
    }
    out
}

/// The module path of every file a `#[path]` mod declaration points at, over
/// the crate-root-relative paths.
pub(super) fn path_overrides(graph: &Graph) -> HashMap<FileId, Vec<String>> {
    let mut out = crate_root_paths(graph);
    let decls: Vec<_> = graph
        .symbols()
        .filter(|s| {
            s.kind == SymbolKind::Module
                && s.role == SymbolRole::Def
                && s.module.is_some()
                && graph.lang_of(s.file) == Some(Lang::Rust)
        })
        .collect();
    if decls.is_empty() {
        return out;
    }
    let by_path: HashMap<&str, FileId> = graph.raw_paths().map(|(f, p)| (p.as_str(), *f)).collect();
    for decl in decls {
        let attr = decl.module.as_deref().unwrap_or_default();
        let dir = graph.raw_dir_of(decl.file);
        let joined = if dir.is_empty() {
            attr.to_string()
        } else {
            format!("{dir}/{attr}")
        };
        let key = crate::module::raw_path_key(&joined);
        if let Some(&target) = by_path.get(key.as_str()) {
            let mut module = out
                .get(&decl.file)
                .cloned()
                .unwrap_or_else(|| graph.module_of(decl.file).to_vec());
            module.push(decl.name.clone());
            out.insert(target, module);
        }
    }
    out
}
