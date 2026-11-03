use std::collections::HashSet;

use ropey::Rope;
use tree_sitter::Node;

use crate::types::{Symbol, SymbolKind, SymbolRole};

/// whether a typescript/tsx `identifier` node names a declaration rather than
/// using a value. the general `(identifier) @ref` capture would otherwise make
/// every declaration reference itself. declaration names the tags queries
/// already capture as defs or imports are dropped by extract_range's range
/// filters; this covers the names no query defines.
///
/// takes the node's parent from the caller: finding one costs a walk down from
/// the root, so a caller that checks several things looks it up once.
pub(crate) fn is_declaration_name(node: Node, parent: Option<Node>, rope: &Rope) -> bool {
    let Some(parent) = parent else {
        return false;
    };
    let is_field = |field: &str| {
        parent
            .child_by_field_name(field)
            .is_some_and(|c| c.id() == node.id())
    };
    match parent.kind() {
        // in `import { a as b }` only the alias binds, `a` names a remote
        // export. import bindings themselves stay refs at their own node so
        // find-usages lists the import; index.rs ignores that self-use
        "import_specifier" => is_field("name") && parent.child_by_field_name("alias").is_some(),
        // index signature keys and tuple labels (aliased to required_parameter,
        // with a `name` field where real params use `pattern`) are names
        "index_signature" | "required_parameter" | "optional_parameter" => is_field("name"),
        // `import x = require("x")` declares x
        "import_require_clause" => parent.named_child(0).is_some_and(|c| c.id() == node.id()),
        // the root of `namespace A.B {}` declares A
        "nested_identifier" => in_namespace_name(parent),
        // the right-hand name of `E.B` / `ns.T` in a type position is a
        // member of its qualifier, not a free type reference
        "nested_type_identifier" => is_field("name"),
        // `export * as ns` introduces a name
        "namespace_export" => true,
        // `export { a as b }`: the alias is a new export name, not a use
        // and with a `from` source the remote name is not a local use either
        "export_specifier" => is_field("alias") || (is_field("name") && is_reexport(parent)),
        // `import a = b.c` declares `a`; `enum E {}` and `namespace N {}`
        // declare their name; a named function expression binds only inside
        "import_alias" => parent.named_child(0).is_some_and(|c| c.id() == node.id()),
        "enum_declaration"
        | "internal_module"
        | "module"
        | "function_expression"
        | "function_signature"
        | "generator_function" => is_field("name"),
        // jsx tag names: closing tags repeat the opening one, lowercase names
        // are html intrinsics, and `a:b` namespace parts are not values. the
        // jsx query re-captures capitalized opening names as refs
        "jsx_closing_element" | "jsx_namespace_name" => true,
        "jsx_opening_element" | "jsx_self_closing_element" if is_field("name") => !rope
            .byte_slice(node.byte_range())
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase()),
        // `</A.B>` repeats the root already counted by the opening tag
        "member_expression" => parent
            .parent()
            .is_some_and(|p| p.kind() == "jsx_closing_element"),
        _ => false,
    }
}

/// the query can match one identifier through several patterns (the general
/// identifier capture plus specific ones); keep a single ref per node.
pub(crate) fn dedupe_refs(out: &mut Vec<Symbol>) {
    let mut seen: HashSet<(usize, usize, SymbolKind)> = HashSet::new();
    out.retain(|s| s.role != SymbolRole::Ref || seen.insert((s.start_byte, s.end_byte, s.kind)));
}

/// whether an export specifier sits in `export { .. } from "src"`
fn is_reexport(specifier: Node) -> bool {
    specifier
        .parent()
        .and_then(|clause| clause.parent())
        .is_some_and(|stmt| stmt.child_by_field_name("source").is_some())
}

/// whether a nested_identifier is (part of) the name of an `internal_module`
fn in_namespace_name(mut node: Node) -> bool {
    while node.kind() == "nested_identifier" {
        let Some(parent) = node.parent() else {
            return false;
        };
        node = parent;
    }
    node.kind() == "internal_module"
}
