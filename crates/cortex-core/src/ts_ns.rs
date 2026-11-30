//! typescript/javascript namespace imports: `import * as ns from "./m"` makes
//! `ns.member` and `ns.Type` uses of definitions in module `m`. the tags
//! query captures the member name; this finds which module its qualifier
//! came from so resolution can look the name up there.

use std::collections::HashMap;

use ropey::Rope;
use tree_sitter::Node;

use crate::lang::Lang;
use crate::ts_refs::is_declaration_name;
use crate::walk::Up;

/// name -> import specifier for every `import * as name from "spec"` of a
/// file, read from the top-level import statements. Empty for other languages.
pub(crate) fn namespace_imports(
    lang: Lang,
    root: Node,
    rope: &Rope,
    dynamic: bool,
) -> HashMap<String, String> {
    if !matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        return HashMap::new();
    }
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
    if dynamic {
        crate::ts_dynamic::namespace_bindings(root, rope, &mut out);
    }
    out
}

/// the import specifier behind the qualifier of a member name (`helper` in
/// `ns.helper`, `T` in the type `ns.T`), when the qualifier is a namespace
/// import of this file.
pub(crate) fn member_module(
    parent: Option<Node>,
    rope: &Rope,
    namespaces: &HashMap<String, String>,
) -> Option<String> {
    let parent = parent?;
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
pub(crate) fn reexport_source(node: Node, parent: Option<Node>, rope: &Rope) -> Option<String> {
    let spec = parent.filter(|p| p.kind() == "export_specifier")?;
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

/// What extraction does with one js/ts capture.
pub(crate) enum Capture {
    /// not a use or definition: drop it
    Skip,
    /// keep it; the module is set for `ns.member` and re-export uses
    Keep(Option<String>),
}

/// The js/ts-only filters of symbol extraction: declaration names are not
/// uses, variance words and stray error-node identifiers are not names, and
/// `ns.member` captures survive only when the qualifier is a namespace import.
pub(crate) fn filter_capture<'t>(
    lang: Lang,
    capture: &str,
    node: Node<'t>,
    rope: &Rope,
    namespaces: &HashMap<String, String>,
    up: &impl Up<'t>,
) -> Capture {
    let js_like = matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript);
    if !js_like {
        return Capture::Keep(None);
    }
    // a dynamic import records its module; a name it binds is an import,
    // not a local or a module constant
    if capture.starts_with("import.dyn") {
        return match crate::ts_dynamic::module_of(capture, node, rope) {
            Some(module) => Capture::Keep(Some(module)),
            None => Capture::Skip,
        };
    }
    if matches!(capture, "def.binding" | "def.const")
        && crate::ts_dynamic::binding_module(node, rope).is_some()
    {
        return Capture::Skip;
    }
    let ns_capture = matches!(capture, "ref.nsmember" | "ref.nstype");
    // every check below reads the parent: look it up once
    let parent = up.up(node);
    // `export { a } from "m"` uses `a` of module m
    let mut module = if capture == "ref" {
        reexport_source(node, parent, rope)
    } else {
        None
    };
    if capture.starts_with("ref")
        && !ns_capture
        && module.is_none()
        && is_declaration_name(node, parent, rope)
    {
        return Capture::Skip;
    }
    // a function-valued declarator is already a @def.function; the const
    // pattern matches every exported declarator
    if capture == "def.const"
        && parent
            .and_then(|p| p.child_by_field_name("value"))
            .is_some_and(|v| matches!(v.kind(), "arrow_function" | "function_expression"))
    {
        return Capture::Skip;
    }
    // the jsx rule tags every capitalized declarator as a component. A
    // top-level non-function one is already the @def.const. Below the top
    // level js/jsx/tsx keep only function-valued declarators as defs, whatever
    // their case (call hierarchy needs them); the rest are locals (@def.binding)
    if capture == "def.function" && parent.is_some_and(|p| drops_function_def(lang, p)) {
        return Capture::Skip;
    }
    // `ns.member` of a namespace import: kept only when the qualifier really
    // is one, and tagged with its module
    if ns_capture {
        module = member_module(parent, rope, namespaces);
        if module.is_none() {
            return Capture::Skip;
        }
    }
    if lang != Lang::JavaScript {
        let in_params_error = in_type_params_error(parent);
        if node.kind() == "identifier" && in_params_error && is_variance_word(node, rope) {
            return Capture::Skip;
        }
        if capture == "def.binding" && parent.is_some_and(|p| p.is_error()) && !in_params_error {
            return Capture::Skip;
        }
    }
    Capture::Keep(module)
}

/// an identifier inside an error node that sits in a type parameter list
fn in_type_params_error(parent: Option<Node>) -> bool {
    parent.is_some_and(|p| {
        p.is_error()
            && p.parent()
                .is_some_and(|g| matches!(g.kind(), "type_parameters" | "type_parameter"))
    })
}

/// `in`, `out` or `const`: a variance modifier the typescript grammar could
/// not parse, not a name.
fn is_variance_word(node: Node, rope: &Rope) -> bool {
    matches!(
        rope.byte_slice(node.byte_range()).to_string().as_str(),
        "in" | "out" | "const"
    )
}

/// whether a declarator's `@def.function` capture is not a definition
fn drops_function_def(lang: Lang, declarator: Node<'_>) -> bool {
    let value_is_fn = declarator
        .child_by_field_name("value")
        .is_some_and(|v| matches!(v.kind(), "arrow_function" | "function_expression"));
    if is_top_level_declarator(declarator) {
        return !value_is_fn;
    }
    if lang == Lang::TypeScript || declarator.kind() != "variable_declarator" {
        return false;
    }
    !value_is_fn
}

/// A declarator the const query tags: any top-level const, let or var,
/// exported or not.
fn is_top_level_declarator(declarator: Node<'_>) -> bool {
    if declarator.kind() != "variable_declarator" {
        return false;
    }
    let Some(decl) = declarator.parent() else {
        return false;
    };
    let Some(holder) = decl.parent() else {
        return false;
    };
    match holder.kind() {
        "program" => true,
        "export_statement" => holder.parent().is_some_and(|p| p.kind() == "program"),
        _ => false,
    }
}
