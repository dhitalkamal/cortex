//! python references the tags query cannot place by shape: any bare name read
//! in an expression (annotations, base classes, except clauses, operands), and
//! names written inside strings (`"Flask"` annotations, `__all__` entries).

use ropey::Rope;
use tree_sitter::Node;

use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// Whether a bare `identifier` is a name being declared or selected rather
/// than read, so the general `(identifier) @ref.use` capture must skip it.
/// Declaration names the query already captures as defs or imports are
/// dropped later by their byte range; this covers the rest.
pub(crate) fn skip_use(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let is_field = |field: &str| {
        parent
            .child_by_field_name(field)
            .is_some_and(|c| c.id() == node.id())
    };
    match parent.kind() {
        // `a.b`: b is selected from a, only a is read
        "attribute" => is_field("attribute"),
        // `f(name=1)`: name is a label
        "keyword_argument" => is_field("name"),
        // a parameter's own name; its default value is a read
        "default_parameter" | "typed_default_parameter" => is_field("name"),
        "function_definition" | "class_definition" | "typed_parameter" | "parameters"
        | "lambda_parameters" => true,
        "import_statement" | "import_from_statement" | "aliased_import" | "dotted_name"
        | "relative_import" | "future_import_statement" | "global_statement"
        | "nonlocal_statement" | "keyword_pattern" | "type_parameter" | "as_pattern_target" => {
            true
        }
        _ => false,
    }
}

/// Whether a string literal sits inside a type annotation, possibly nested in
/// a subscript (`Optional["Foo"]`) or a union (`"Foo" | None`).
pub(crate) fn in_annotation(node: Node) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        match p.kind() {
            "type" => return true,
            "subscript" | "generic_type" | "type_parameter" | "binary_operator" | "tuple"
            | "list" | "attribute" => cur = p.parent(),
            _ => return false,
        }
    }
    false
}

/// Quiet references for the identifiers written in a string that is a type
/// annotation or an `__all__` entry (`"Optional[Foo]"` reads Optional and
/// Foo). Names after a `.` are attributes and are skipped.
pub(crate) fn string_refs(node: Node, rope: &Rope, file: FileId) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut c = node.walk();
    for part in node.named_children(&mut c) {
        match part.kind() {
            // an f-string cannot be an annotation, so any interpolation voids it
            "interpolation" => return Vec::new(),
            "string_content" => push_idents(part, rope, file, &mut out),
            _ => {}
        }
    }
    out
}

fn push_idents(part: Node, rope: &Rope, file: FileId, out: &mut Vec<Symbol>) {
    let text = rope.byte_slice(part.byte_range()).to_string();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_alphabetic() || b == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        // `mod.Name`: Name is an attribute of mod
        let after_dot = start > 0 && bytes[start - 1] == b'.';
        if after_dot {
            continue;
        }
        let at = part.start_byte() + start;
        out.push(Symbol {
            name: text[start..i].to_string(),
            role: SymbolRole::Ref,
            file,
            start_byte: at,
            end_byte: at + (i - start),
            scope: None,
            kind: SymbolKind::Reference,
            module: None,
            container: None,
            exported: true,
            attributed: false,
            quiet: true,
            inline_mod: None,
        });
    }
}

/// Whether an import binding is an explicit re-export: the redundant alias
/// `from m import x as x` / `import x as x`, which linters take as intent.
pub(crate) fn is_redundant_alias(node: Node, rope: &Rope) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    parent.kind() == "aliased_import"
        && parent.child_by_field_name("name").is_some_and(|n| {
            rope.byte_slice(n.byte_range()) == rope.byte_slice(node.byte_range())
        })
}
