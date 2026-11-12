//! Works around a tree-sitter-typescript gap: generic call signatures in an
//! interface that follow each other without a semicolon
//!
//! ```ts
//! interface H {
//!   <P extends string>(h: P): Out<A, B>
//!   <P extends string>(h: P, i: I): Out<A, B>
//! }
//! ```
//!
//! parse as a comparison (`Out<A, B> < P`), the interface body turns into
//! error nodes, and every type after it reads as unresolved (hono's
//! `HandlerInterface`). TypeScript itself inserts the semicolon at the line
//! break. The retry below swaps that newline for a `;` of the same byte
//! length, so every offset stays valid, and keeps the result only if it has
//! fewer error nodes than the plain parse.

use ropey::Rope;
use tree_sitter::{Node, Parser, Tree};

use crate::parse::reparse;

/// Parse `rope` cold; when the plain parse has errors, try again with the
/// missing semicolons inserted and keep whichever tree has fewer errors.
pub fn parse_ts(parser: &mut Parser, rope: &Rope) -> Tree {
    let tree = reparse(parser, rope, None);
    if !tree.root_node().has_error() {
        return tree;
    }
    let mut bytes: Vec<u8> = rope.bytes().collect();
    if !insert_semicolons(&mut bytes) {
        return tree;
    }
    match parser.parse(&bytes, None) {
        Some(fixed) if error_count(fixed.root_node()) < error_count(tree.root_node()) => fixed,
        _ => tree,
    }
}

/// Replace a newline with `;` when the next line starts with `<` and the
/// previous token is the `>` closing a type argument list (not `=>`).
/// Returns whether anything changed.
/// Comments between the two tokens are skipped.
fn insert_semicolons(src: &mut [u8]) -> bool {
    let mut changed = false;
    // last code byte seen, and the newline that followed it, if any
    let mut last_sig: Option<usize> = None;
    let mut pending_nl: Option<usize> = None;
    let mut i = 0;
    while i < src.len() {
        let b = src[i];
        if b == b'/' && src.get(i + 1) == Some(&b'/') {
            while i < src.len() && src[i] != b'\n' {
                i += 1;
            }
            // the newline ending a line comment counts as the first one
            continue;
        }
        if b == b'/' && src.get(i + 1) == Some(&b'*') {
            i += 2;
            while i < src.len() && !(src[i] == b'*' && src.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            i += 2;
            continue;
        }
        if b == b'\n' {
            if pending_nl.is_none() {
                pending_nl = Some(i);
            }
        } else if !b.is_ascii_whitespace() {
            if let (b'<', Some(nl), Some(p)) = (b, pending_nl, last_sig) {
                // a type can also end in a name, a tuple or a parenthesized type
                let after_type_args = (src[p] == b'>' && !(p > 0 && src[p - 1] == b'='))
                    || matches!(src[p], b']' | b')' | b'_' | b'$')
                    || src[p].is_ascii_alphanumeric();
                if after_type_args {
                    src[nl] = b';';
                    changed = true;
                }
            }
            pending_nl = None;
            last_sig = Some(i);
        }
        i += 1;
    }
    changed
}

/// Error and missing nodes in the tree.
fn error_count(root: Node) -> usize {
    let mut n = 0;
    let mut c = root.walk();
    'walk: loop {
        let node = c.node();
        if node.is_error() || node.is_missing() {
            n += 1;
        }
        // skip subtrees without errors
        if node.has_error() && c.goto_first_child() {
            continue;
        }
        loop {
            if c.goto_next_sibling() {
                break;
            }
            if !c.goto_parent() {
                break 'walk;
            }
        }
    }
    n
}
