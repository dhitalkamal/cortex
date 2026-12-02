//! Position-level facts the code graph needs from the syntax tree: which def
//! encloses a use, whether a use is a call, and where inheritance names sit.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::Engine;
use crate::hierarchy::def_name;
use crate::index::Index;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// A resolved "sub is-a sup" link with the position of the super type's name.
pub struct InheritLink {
    pub sub: Symbol,
    pub sup: Symbol,
    pub file: FileId,
    pub at: usize,
}

/// The def boundaries and call sites of one file, read in a single walk: the
/// graph asks about every use, and a lookup per use from the root is slow in
/// a file with thousands of top-level items.
pub struct FileShape {
    /// (start, end, name start, enclosing span) of each def node, in tree order
    defs: Vec<(usize, usize, usize, Option<usize>)>,
    /// start bytes of the name token of each callee
    calls: HashSet<usize>,
}

impl FileShape {
    /// Start byte of the name of the innermost def containing `byte`.
    pub fn enclosing_def_start(&self, byte: usize) -> Option<usize> {
        let mut i = self.defs.partition_point(|d| d.0 <= byte).checked_sub(1)?;
        loop {
            let (_, end, name, parent) = self.defs[i];
            if byte < end {
                return Some(name);
            }
            i = parent?;
        }
    }

    /// Whether the name token at `byte` is the callee of a call or `new`:
    /// `f()`, `a.f()`, `A::f()`, `f::<T>()`, `new F()`.
    pub fn is_call(&self, byte: usize) -> bool {
        self.calls.contains(&byte)
    }
}

/// The name token a callee expression ends in: `a.b.f` -> `f`.
fn callee_name(mut n: Node) -> Node {
    loop {
        let next = match n.kind() {
            "member_expression" => n.child_by_field_name("property"),
            "attribute" => n.child_by_field_name("attribute"),
            "field_expression" | "selector_expression" => n.child_by_field_name("field"),
            "scoped_identifier" | "scoped_type_identifier" => n.child_by_field_name("name"),
            "generic_function" => n.child_by_field_name("function"),
            _ => None,
        };
        match next {
            Some(inner) => n = inner,
            None => return n,
        }
    }
}

impl Engine {
    /// The def boundaries and call sites of a file.
    pub fn file_shape(&self, file: FileId) -> Option<FileShape> {
        let mut shape = FileShape {
            defs: Vec::new(),
            calls: HashSet::new(),
        };
        // open def spans as (end, index in shape.defs), innermost last
        let mut open: Vec<(usize, usize)> = Vec::new();
        let mut cursor = self.tree_of(file)?.walk();
        loop {
            let n = cursor.node();
            while open.last().is_some_and(|o| o.0 <= n.start_byte()) {
                open.pop();
            }
            if let Some(name) = def_name(n) {
                shape.defs.push((
                    n.start_byte(),
                    n.end_byte(),
                    name.start_byte(),
                    open.last().map(|o| o.1),
                ));
                open.push((n.end_byte(), shape.defs.len() - 1));
            }
            let callee = match n.kind() {
                "call_expression" | "call" => n.child_by_field_name("function"),
                "new_expression" => n.child_by_field_name("constructor"),
                _ => None,
            };
            if let Some(c) = callee {
                shape.calls.insert(callee_name(c).start_byte());
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return Some(shape);
                }
            }
        }
    }

    /// (importing file, path literal start byte, imported file) for every go
    /// import of an in-project package, blank and dot imports included: they
    /// bind no symbol, so the symbol-based import links never see them.
    pub fn go_import_links(&self, index: &Index) -> Vec<(FileId, usize, FileId)> {
        let mut out = Vec::new();
        for (&file, state) in &self.files {
            if state.lang != crate::lang::Lang::Go {
                continue;
            }
            let src = state.rope.to_string();
            let mut cursor = state.tree.walk();
            let mut done = false;
            while !done {
                let node = cursor.node();
                if node.kind() == "import_spec" {
                    if let Some(path) = node.child_by_field_name("path") {
                        let spec = src.get(path.byte_range()).unwrap_or("");
                        let spec = spec.trim_matches(|c| c == '"' || c == '`');
                        for to in index.go_import_files(file, spec) {
                            out.push((file, path.start_byte(), to));
                        }
                    }
                }
                if cursor.goto_first_child() {
                    continue;
                }
                while !cursor.goto_next_sibling() {
                    if !cursor.goto_parent() {
                        done = true;
                        break;
                    }
                }
            }
        }
        out
    }

    /// Every inheritance edge whose both ends resolve to type definitions.
    pub fn inherit_links(&self, index: &Index) -> Vec<InheritLink> {
        let mut out = Vec::new();
        for (&file, state) in &self.files {
            let src = state.rope.to_string();
            let edges = crate::inherit::edges(&state.tree, &src);
            if edges.is_empty() {
                continue;
            }
            let mut at: HashMap<usize, Vec<&Symbol>> = HashMap::new();
            for s in self.graph.symbols_of(file) {
                if s.role != SymbolRole::MemberRef {
                    at.entry(s.start_byte).or_default().push(s);
                }
            }
            let types_at = |byte: usize| -> Vec<&Symbol> {
                let mut found: Vec<&Symbol> = Vec::new();
                for s in at.get(&byte).into_iter().flatten() {
                    if s.role == SymbolRole::Def {
                        found.push(s);
                    } else {
                        found.extend(index.resolve(s));
                    }
                }
                found.retain(|d| d.role == SymbolRole::Def && is_type(d.kind));
                found.sort_by_key(|d| (d.file, d.start_byte));
                found.dedup_by_key(|d| (d.file, d.start_byte));
                found
            };
            for e in edges {
                let subs = types_at(e.sub_at);
                for sup in types_at(e.sup_at) {
                    for sub in &subs {
                        out.push(InheritLink {
                            sub: (*sub).clone(),
                            sup: sup.clone(),
                            file,
                            at: e.sup_at,
                        });
                    }
                }
            }
        }
        out
    }
}

fn is_type(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Class
            | SymbolKind::Interface
            | SymbolKind::TypeAlias
    )
}
