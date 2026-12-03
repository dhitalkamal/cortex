//! Dead files: loaded source files nothing imports, that no entry point,
//! test, config or crate declaration keeps alive.

use std::collections::{BTreeSet, HashSet};

use cortex_core::index::{Index, Resolution};
use cortex_core::{FileId, SymbolKind, SymbolRole};

use crate::agent::Agent;
use crate::dead_code_export_from::rescue_export_from;
use crate::dead_code_facts::{tongue_of, Facts, Tongue};
use crate::dead_code_imports::imported_files;
use crate::dead_code_mdx::mdx_imported_files;
use crate::dead_code_namespace::namespace_imports;
use crate::dead_code_reach::{key, Buckets};

pub(crate) fn dead_files(
    agent: &Agent,
    facts: &Facts,
    index: &Index,
    res: &Resolution,
    importers: &Buckets,
) -> BTreeSet<FileId> {
    let importing = imported_by_other_file(agent, importers);
    let declared = declared_rust_files(agent, index);
    let mut imported = imported_files(agent, index);
    imported.extend(namespace_imports(agent, index).into_iter().map(|(_, m)| m));
    imported.extend(mdx_imported_files(agent));
    let mut dead: BTreeSet<FileId> = agent
        .engine
        .open_files()
        .into_iter()
        .filter(|f| {
            let Some(path) = agent.engine.path_of(*f) else {
                return false;
            };
            // go files in a package never import each other
            tongue_of(&path).is_some_and(|t| t != Tongue::Go)
                && !facts.is_entry_file(&path)
                && !facts.is_test(&path)
                && !facts.is_star_reexported(&path)
                && !facts.is_config_or_root(&path)
                && !declared.contains(f)
                && res.dependents_of(*f).is_empty()
                && !importing.contains(f)
                && !imported.contains(f)
        })
        .collect();
    rescue_export_from(agent, &mut dead);
    dead
}

// an import line that brings one of the file's defs into another file (a
// re-export in a package init) uses the file without referencing the def
fn imported_by_other_file(agent: &Agent, importers: &Buckets) -> HashSet<FileId> {
    agent
        .engine
        .graph()
        .definitions()
        .iter()
        .filter(|d| {
            importers
                .get(&key(d))
                .is_some_and(|b| b.iter().any(|i| i.file != d.file))
        })
        .map(|d| d.file)
        .collect()
}

// a rust `mod x;` always compiles the file it names, used or not
fn declared_rust_files(agent: &Agent, index: &Index) -> BTreeSet<FileId> {
    agent
        .engine
        .graph()
        .definitions()
        .iter()
        .filter(|d| d.role == SymbolRole::Def && d.kind == SymbolKind::Module)
        .filter(|d| {
            agent
                .engine
                .path_of(d.file)
                .is_some_and(|p| tongue_of(&p) == Some(Tongue::Rust))
        })
        .flat_map(|d| index.module_decl_files(d))
        .collect()
}
