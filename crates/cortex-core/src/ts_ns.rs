//! typescript/javascript namespace imports: `import * as ns from "./m"` makes
//! `ns.member` and `ns.Type` uses of definitions in module `m`. the tags
//! query captures the member name; this finds which module its qualifier
//! came from so resolution can look the name up there.

use std::collections::HashMap;

use ropey::Rope;
use tree_sitter::Node;

/// name -> import specifier for every `import * as name from "spec"` of a
/// file, read from the top-level import statements.
pub(crate) fn namespace_imports(root: Node, rope: &Rope) -> HashMap<String, String> {
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let mut out = HashMap::new();
    let mut cur = root.walk();
    for stmt in root.children(&mut cur) {
        if stmt.kind() != "import_statement" {
            continue;
        }
        let Some(src) = stmt.child_by_field_name("source") else {
            continue;
        };
        let spec = text(src.named_child(0).unwrap_or(src));
        let mut inner = stmt.walk();
        for clause in stmt.children(&mut inner) {
            if clause.kind() != "import_clause" {
                continue;
            }
            let mut c = clause.walk();
            for part in clause.children(&mut c) {
                if part.kind() == "namespace_import" {
                    if let Some(id) = part.named_child(0) {
                        out.insert(text(id), spec.clone());
                    }
                }
            }
        }
    }
    out
}

/// the import specifier behind the qualifier of a member name (`helper` in
/// `ns.helper`, `T` in the type `ns.T`), when the qualifier is a namespace
/// import of this file.
pub(crate) fn member_module(
    node: Node,
    rope: &Rope,
    namespaces: &HashMap<String, String>,
) -> Option<String> {
    let parent = node.parent()?;
    let qualifier = match parent.kind() {
        "member_expression" => parent.child_by_field_name("object")?,
        "nested_type_identifier" => parent.child_by_field_name("module")?,
        _ => return None,
    };
    if qualifier.kind() != "identifier" {
        return None;
    }
    namespaces
        .get(&rope.byte_slice(qualifier.byte_range()).to_string())
        .cloned()
}

/// the source module of `export { name } from "spec"` when `node` is the
/// exported name: unlike a local export list it names a definition elsewhere,
/// so it is a use of that definition.
pub(crate) fn reexport_source(node: Node, rope: &Rope) -> Option<String> {
    let spec = node.parent().filter(|p| p.kind() == "export_specifier")?;
    if spec.child_by_field_name("name")?.id() != node.id() {
        return None;
    }
    let stmt = spec.parent()?.parent()?;
    let src = stmt.child_by_field_name("source")?;
    Some(
        rope.byte_slice(src.named_child(0).unwrap_or(src).byte_range())
            .to_string(),
    )
}
