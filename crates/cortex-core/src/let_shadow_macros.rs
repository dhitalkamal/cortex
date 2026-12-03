//! binders written inside macro token trees. A token tree is not parsed, so
//! a `|a|` closure parameter or a `let a` in `m!(..)` never shows up as a
//! pattern; the tokens are read instead. Over-collecting is safe (a receiver
//! just stays untyped), so the rules are loose on purpose.

use ropey::Rope;
use tree_sitter::Node;

/// (name, start byte) of every binder-like identifier directly inside a
/// token tree: one right after `let`/`mut`/`ref`/`for`/`|`, one between a
/// pair of `|` tokens, or one right before a `|`.
pub(crate) fn token_binders(tree: Node, rope: &Rope) -> Vec<(String, usize)> {
    let mut cursor = tree.walk();
    let kids: Vec<Node> = tree.children(&mut cursor).collect();
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let mut out = Vec::new();
    let mut in_pipes = false;
    for (i, n) in kids.iter().enumerate() {
        let t = text(*n);
        if t == "|" {
            in_pipes = !in_pipes;
            continue;
        }
        if n.kind() != "identifier" {
            continue;
        }
        let after_binder =
            i > 0 && matches!(text(kids[i - 1]).as_str(), "let" | "mut" | "ref" | "for");
        let before_pipe = kids.get(i + 1).is_some_and(|k| text(*k) == "|");
        if in_pipes || after_binder || before_pipe {
            out.push((t, n.start_byte()));
        }
    }
    out
}
