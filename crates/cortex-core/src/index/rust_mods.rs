//! rust `#[path = "x.rs"] mod name;`: the file x.rs (relative to the declaring
//! file's directory) is module `declaring::name`, whatever its own path says.

use std::collections::HashMap;

use crate::graph::Graph;
use crate::lang::Lang;
use crate::types::{FileId, SymbolKind, SymbolRole};

/// The module path of every file a `#[path]` mod declaration points at.
pub(super) fn path_overrides(graph: &Graph) -> HashMap<FileId, Vec<String>> {
    let mut out = HashMap::new();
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
    let by_path: HashMap<&str, FileId> = graph
        .raw_paths()
        .map(|(f, p)| (p.as_str(), *f))
        .collect();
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
            let mut module = graph.module_of(decl.file).to_vec();
            module.push(decl.name.clone());
            out.insert(target, module);
        }
    }
    out
}
