use std::collections::HashSet;

use tree_sitter::Tree;

use crate::graph::Graph;
use crate::quickfix::is_def_kind;
use crate::types::{FileId, Symbol};

/// Definitions whose body contains a call resolving to `name` (incoming calls).
pub fn callers<'a>(
    graph: &Graph,
    tree_of: impl Fn(FileId) -> Option<&'a Tree>,
    file: FileId,
    name: &str,
) -> Vec<Symbol> {
    let Some(def) = def_named(graph, file, name) else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for u in graph.usages(&def) {
        let Some(tree) = tree_of(u.file) else {
            continue;
        };
        if let Some(name_start) = enclosing_def_name_start(tree, u.start_byte) {
            if let Some(caller) = graph.symbol_at(u.file, name_start) {
                if seen.insert((caller.file, caller.start_byte)) {
                    out.push(caller.clone());
                }
            }
        }
    }
    out
}

/// Definitions the references inside `name`'s body resolve to (outgoing calls).
pub fn callees<'a>(
    graph: &Graph,
    tree_of: impl Fn(FileId) -> Option<&'a Tree>,
    file: FileId,
    name: &str,
) -> Vec<Symbol> {
    let Some(def) = def_named(graph, file, name) else {
        return vec![];
    };
    let Some(tree) = tree_of(file) else {
        return vec![];
    };
    let Some((lo, hi)) = enclosing_def_range(tree, def.start_byte) else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for r in graph.references() {
        if r.file == file && r.start_byte >= lo && r.start_byte < hi {
            for callee in graph.resolve(&r) {
                if seen.insert((callee.file, callee.start_byte)) {
                    out.push(callee);
                }
            }
        }
    }
    out
}

fn def_named(graph: &Graph, file: FileId, name: &str) -> Option<Symbol> {
    graph
        .definitions()
        .into_iter()
        .find(|d| d.file == file && d.name == name)
}

/// The name-identifier start of the definition enclosing a byte offset — used to
/// map a reference back to the function that contains it (its caller).
pub fn enclosing_def_name_start(tree: &Tree, byte: usize) -> Option<usize> {
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        if is_def_kind(n.kind()) {
            return n.child_by_field_name("name").map(|name| name.start_byte());
        }
        node = n.parent();
    }
    None
}

/// The byte range of the definition enclosing a byte offset — used to find the
/// references inside a function's body (its callees).
pub fn enclosing_def_range(tree: &Tree, byte: usize) -> Option<(usize, usize)> {
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        if is_def_kind(n.kind()) {
            return Some((n.start_byte(), n.end_byte()));
        }
        node = n.parent();
    }
    None
}
