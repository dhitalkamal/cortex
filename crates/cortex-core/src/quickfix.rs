use ropey::Rope;
use tree_sitter::Tree;

use crate::graph::Graph;
use crate::intent::QuickFix;
use crate::lang::Lang;
use crate::types::{FileId, SymbolKind, SymbolRole};

pub fn is_def_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "function_definition"
            | "class_definition"
            | "function_declaration"
            | "class_declaration"
            | "interface_declaration"
            | "method_definition"
            | "method_declaration"
    )
}

fn is_import_kind(kind: &str) -> bool {
    matches!(
        kind,
        "use_declaration" | "import_from_statement" | "import_statement"
    )
}

/// The byte range of the enclosing node whose kind matches `pred` — what a
/// "remove" fix deletes, extended to eat one trailing newline.
fn enclosing_range(
    tree: &Tree,
    rope: &Rope,
    byte: usize,
    pred: fn(&str) -> bool,
) -> (usize, usize) {
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        if pred(n.kind()) {
            let mut end = n.end_byte();
            if end < rope.len_bytes() && rope.char(rope.byte_to_char(end)) == '\n' {
                end += 1;
            }
            return (n.start_byte(), end);
        }
        node = n.parent();
    }
    (byte, byte)
}

/// Quick-fixes available at a position: create a missing definition for an
/// unresolved reference, or remove an unused scoped definition. Each is emitted
/// as a `QuickFix` that compiles to an `Intent`.
pub fn for_position(
    graph: &Graph,
    tree: &Tree,
    rope: &Rope,
    lang: Lang,
    file: FileId,
    byte: usize,
    arg_type: &dyn Fn(usize, usize) -> Option<String>,
) -> Vec<QuickFix> {
    let Some(sym) = graph.symbol_at(file, byte) else {
        return vec![];
    };

    if sym.role == SymbolRole::Ref {
        if !graph.resolve(sym).is_empty() || lang.is_builtin(&sym.name) {
            return vec![];
        }
        let at = rope.len_bytes();
        let (title, stub) = if sym.kind == SymbolKind::TypeRef {
            (
                format!("Create type `{}`", sym.name),
                lang.type_stub(&sym.name),
            )
        } else {
            // a call we cannot mirror gets no fix rather than a wrong stub
            let Some(fix) = crate::quickfix_stub::create_function(
                lang,
                tree,
                rope,
                sym.start_byte,
                &sym.name,
                arg_type,
            ) else {
                return vec![];
            };
            fix
        };
        return vec![QuickFix {
            title,
            file,
            start: at,
            old_end: at,
            text: format!("\n{stub}\n"),
        }];
    }

    if sym.role == SymbolRole::Import {
        if graph.import_is_used(sym) {
            return vec![];
        }
        let (start, end) = enclosing_range(tree, rope, sym.start_byte, is_import_kind);
        return vec![QuickFix {
            title: format!("Remove unused import `{}`", sym.name),
            file,
            start,
            old_end: end,
            text: String::new(),
        }];
    }

    if sym.scope.is_some() && sym.kind != SymbolKind::Binding && graph.use_count(sym) == 0 {
        let (start, end) = enclosing_range(tree, rope, sym.start_byte, is_def_kind);
        return vec![QuickFix {
            title: format!("Remove unused `{}`", sym.name),
            file,
            start,
            old_end: end,
            text: String::new(),
        }];
    }

    vec![]
}
