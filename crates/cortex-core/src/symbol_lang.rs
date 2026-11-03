//! small per-language predicates and name rules used by symbol extraction
//! (ruby open calls, go qualified types and import names).

use tree_sitter::Node;

/// ruby: whether a call may reach a method outside the project: it has a
/// receiver (`OS.mac?`, type unknown) or sits in a subclass, where a bare call
/// can be a DSL method inherited from a framework base (`url "..."`).
pub(crate) fn ruby_call_is_open(node: Node) -> bool {
    let Some(call) = node.parent().filter(|p| p.kind() == "call") else {
        return false;
    };
    if call.child_by_field_name("receiver").is_some() {
        return true;
    }
    let mut cur = call.parent();
    while let Some(p) = cur {
        if p.kind() == "class" && p.child_by_field_name("superclass").is_some() {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// go: true when `node` is the `name` of a `pkg.Name` qualified type.
pub(crate) fn is_qualified_type_name(node: Node) -> bool {
    node.parent().is_some_and(|p| {
        p.kind() == "qualified_type"
            && p.child_by_field_name("name")
                .is_some_and(|n| n.id() == node.id())
    })
}

/// go: the package name an unaliased import binds, the last path segment of
/// the quoted path (`"net/http"` -> `http`).
pub(crate) fn go_import_name(literal: &str) -> String {
    let path = literal.trim_matches(|c| c == '"' || c == '`');
    let mut segs = path.rsplit('/');
    let mut last = segs.next().unwrap_or(path);
    // a major-version directory (/v2) is not the package name
    if is_major_version(last) {
        last = segs.next().unwrap_or(last);
    }
    // gopkg.in style suffix: yaml.v3 -> yaml
    if let Some((base, ver)) = last.rsplit_once('.') {
        if is_major_version(ver) {
            last = base;
        }
    }
    // go-foo / foo-go name the package foo by convention
    let last = last.strip_prefix("go-").unwrap_or(last);
    let last = last.strip_suffix("-go").unwrap_or(last);
    last.to_string()
}

/// `v2`, `v10`: a go module major-version path element.
pub(crate) fn is_major_version(seg: &str) -> bool {
    seg.strip_prefix('v')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
