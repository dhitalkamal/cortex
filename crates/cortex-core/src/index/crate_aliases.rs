//! rust facade crates: `pub extern crate grep_printer as printer;` in crate
//! `grep` makes `grep::printer::x` grep_printer's `x`. Each module of the
//! aliased crate is also keyed under the alias, so every path lookup reaches
//! it without knowing about aliases.

use std::collections::HashMap;

use super::crate_key;
use crate::graph::Graph;
use crate::types::FileId;

pub(super) fn mirror_crate_aliases(
    graph: &Graph,
    crate_modules: &HashMap<FileId, Vec<String>>,
    modules: &mut HashMap<Vec<String>, Vec<FileId>>,
) {
    let mut added: Vec<(Vec<String>, Vec<FileId>)> = Vec::new();
    for (file, aliases) in graph.crate_aliases() {
        // only a file inside a crate has a module key to hang the alias on
        let Some(here) = crate_modules.get(file) else {
            continue;
        };
        for (alias, krate) in aliases.iter().filter(|(_, k)| graph.is_crate(k)) {
            let from = crate_key(krate, &[]);
            for (key, files) in modules.iter().filter(|(k, _)| k.starts_with(&from)) {
                let mut to = here.clone();
                to.push(alias.clone());
                to.extend(key[1..].iter().cloned());
                added.push((to, files.clone()));
            }
        }
    }
    // a real module of that name wins: rustc rejects the clash anyway
    for (key, files) in added {
        modules.entry(key).or_insert(files);
    }
}
