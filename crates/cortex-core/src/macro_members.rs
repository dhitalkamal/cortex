//! `recv.name` written inside a rust macro call. The macro's arguments are a
//! flat token tree, so the grammar gives no field or call expression there;
//! the pair is read off adjacent tokens instead and handed to the member-use
//! pass, which types the receiver like any other.

use tree_sitter::Node;

/// Tags pattern: an identifier or `self` token, a `.` token, then an
/// identifier token, inside a macro's token tree.
pub(crate) const PATTERN: &str =
    "(token_tree [(identifier) (self)] @member.recv . \".\" . (identifier) @member.name)";

/// Whether a captured pair really is a `recv.name` member use: the receiver is
/// the start of the expression (not a chain link or path tail) and the
/// pair is not part of a `macro_rules!` template.
pub(crate) fn accepts(recv: Node, name: Node) -> bool {
    recv.parent().is_some_and(|p| p.kind() == "token_tree")
        && name.prev_sibling().is_some_and(|dot| dot.kind() == ".")
        && !recv
            .prev_sibling()
            .is_some_and(|t| matches!(t.kind(), "." | "::"))
        && !crate::rust_paths::in_macro_definition(name)
}

/// Whether `name` is the member name of a macro-token `recv.name` use, so the
/// plain reference for the same token is dropped.
pub(crate) fn is_member_name(name: Node) -> bool {
    if name.parent().is_none_or(|p| p.kind() != "token_tree") {
        return false;
    }
    let Some(dot) = name.prev_sibling().filter(|d| d.kind() == ".") else {
        return false;
    };
    dot.prev_sibling()
        .is_some_and(|recv| matches!(recv.kind(), "identifier" | "self") && accepts(recv, name))
}

/// Whether the member is called: its token is followed by a `( .. )` group.
pub(crate) fn is_call(name: Node) -> bool {
    name.next_sibling()
        .is_some_and(|t| t.kind() == "token_tree" && t.child(0).is_some_and(|c| c.kind() == "("))
}
