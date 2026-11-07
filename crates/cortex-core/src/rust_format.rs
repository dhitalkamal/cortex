//! rust format captures: the `tag` in `format!("dir-{tag}")` or `{width:>4}`
//! is a use of `tag`, but it sits inside a string literal the grammar does not
//! parse. Each capture becomes a quiet reference at its exact byte range.

use ropey::Rope;
use tree_sitter::{Node, Tree, TreeCursor};

use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// The `{name}` / `{name:spec}` captures in a format string's text, as
/// (byte offset in `text`, name). `{{` is an escaped brace, and positional or
/// empty `{}` / `{0}` hold no name.
pub(crate) fn captures(text: &str) -> Vec<(usize, &str)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        if bytes.get(i + 1) == Some(&b'{') {
            i += 2;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
            end += 1;
        }
        let ident = &text[start..end];
        let closes = matches!(bytes.get(end), Some(b'}') | Some(b':'));
        let named = ident
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_');
        if closes && named {
            out.push((start, ident));
        }
        i = end.max(i + 1);
    }
    out
}

/// Quiet references for the format captures in every string literal that is a
/// macro argument and overlaps `[lo, hi)`. A cursor jumps to the first child at
/// `lo`, so an edit near the end of a big file does not visit every item.
pub(crate) fn format_refs(
    tree: &Tree,
    rope: &Rope,
    file: FileId,
    lo: usize,
    hi: usize,
) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    visit(&mut cursor, rope, file, lo, hi, &mut out);
    out
}

fn visit(
    cursor: &mut TreeCursor,
    rope: &Rope,
    file: FileId,
    lo: usize,
    hi: usize,
    out: &mut Vec<Symbol>,
) {
    let node = cursor.node();
    if node.kind() == "string_literal" && in_macro_args(node) {
        push_captures(node, rope, file, out);
        return;
    }
    if cursor.goto_first_child_for_byte(lo).is_none() {
        return;
    }
    loop {
        if cursor.node().start_byte() >= hi {
            break;
        }
        visit(cursor, rope, file, lo, hi, out);
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    cursor.goto_parent();
}

fn push_captures(node: Node, rope: &Rope, file: FileId, out: &mut Vec<Symbol>) {
    let text = rope.byte_slice(node.byte_range()).to_string();
    for (offset, name) in captures(&text) {
        let start = node.start_byte() + offset;
        out.push(Symbol {
            name: name.to_string(),
            role: SymbolRole::Ref,
            file,
            start_byte: start,
            end_byte: start + name.len(),
            scope: None,
            kind: SymbolKind::Reference,
            module: None,
            container: None,
            exported: true,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        });
    }
}

fn in_macro_args(node: Node) -> bool {
    node.parent().is_some_and(|p| p.kind() == "token_tree")
}

#[cfg(test)]
mod tests {
    use super::captures;

    #[test]
    fn named_captures_only_and_escapes_skipped() {
        let names: Vec<&str> = captures(r#""{a} {{b}} {} {0} {c:>4} {_d} {e.f}""#)
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        assert_eq!(names, vec!["a", "c", "_d"]);
    }
}
