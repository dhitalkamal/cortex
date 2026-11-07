//! rust format captures: the `tag` in `format!("dir-{tag}")` or `{width:>4}`
//! is a use of `tag`, but it sits inside a string literal the grammar does not
//! parse. Each capture becomes a quiet reference at its exact byte range.

use ropey::Rope;
use tree_sitter::{Node, Tree, TreeCursor};

use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// The `{name}` / `{name:spec}` captures in a format string's text, as
/// (byte offset in `text`, name). `{{` is an escaped brace, and positional or
/// empty `{}` / `{0}` hold no name. A spec can name more arguments: `{:>w$}`
/// and `{:.p$}` read `w` / `p` as width and precision.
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
        let end = ident_end(bytes, start);
        let ident = &text[start..end];
        let closes = matches!(bytes.get(end), Some(b'}') | Some(b':'));
        if closes && is_ident_start(ident) {
            out.push((start, ident));
        }
        if bytes.get(end) == Some(&b':') {
            spec_args(text, end + 1, &mut out);
        }
        i = end.max(i + 1);
    }
    out
}

fn ident_end(bytes: &[u8], from: usize) -> usize {
    let mut end = from;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    end
}

fn is_ident_start(ident: &str) -> bool {
    ident
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

/// Names written as `name$` in a format spec (from `from` to the closing
/// brace). Digits-only `1$` is positional and holds no name.
fn spec_args<'a>(text: &'a str, from: usize, out: &mut Vec<(usize, &'a str)>) {
    let bytes = text.as_bytes();
    let mut j = from;
    while j < bytes.len() && bytes[j] != b'}' && bytes[j] != b'{' {
        let end = ident_end(bytes, j);
        if end > j {
            if bytes.get(end) == Some(&b'$') && is_ident_start(&text[j..end]) {
                out.push((j, &text[j..end]));
            }
            j = end;
        } else {
            j += 1;
        }
    }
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
        if is_serde_path_value(node, rope) {
            push_serde_path(node, rope, file, out);
        } else {
            push_captures(node, rope, file, out);
        }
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
        push_ref(out, file, node.start_byte() + offset, name);
    }
}

fn push_ref(out: &mut Vec<Symbol>, file: FileId, start: usize, name: &str) {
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

/// serde keys whose string value is a path to a function or module.
const SERDE_PATH_KEYS: [&str; 6] = [
    "serialize_with",
    "deserialize_with",
    "with",
    "default",
    "skip_serializing_if",
    "getter",
];

/// Whether the string is the value of `key = "path"` in a `#[serde(..)]`
/// attribute, where `key` names a function or module.
fn is_serde_path_value(node: Node, rope: &Rope) -> bool {
    let (Some(eq), Some(token_tree)) = (node.prev_sibling(), node.parent()) else {
        return false;
    };
    let Some(key) = eq.prev_sibling().filter(|_| eq.kind() == "=") else {
        return false;
    };
    let text_of = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let in_serde = token_tree.parent().is_some_and(|attr| {
        attr.kind() == "attribute"
            && attr
                .child(0)
                .is_some_and(|n| n.kind() == "identifier" && text_of(n) == "serde")
    });
    // `default` is a keyword token, not an identifier, so the kind is not checked
    in_serde && SERDE_PATH_KEYS.contains(&text_of(key).as_str())
}

/// One quiet ref per segment of the path inside the string (`"a::b"` names
/// both `a` and `b`); `self`, `super` and `crate` bind nothing.
fn push_serde_path(node: Node, rope: &Rope, file: FileId, out: &mut Vec<Symbol>) {
    let text = rope.byte_slice(node.byte_range()).to_string();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let end = ident_end(bytes, i);
        if end == i {
            i += 1;
            continue;
        }
        let seg = &text[i..end];
        if is_ident_start(seg) && !matches!(seg, "self" | "super" | "crate") {
            push_ref(out, file, node.start_byte() + i, seg);
        }
        i = end;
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
