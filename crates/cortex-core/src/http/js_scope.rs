//! ts/js file facts the http detector needs: imports, module-level consts,
//! which names are axios or ky, and whether `fetch` is the global one.
//! Everything is read off the syntax tree; an odd shape means "not found".

use std::collections::HashMap;

use tree_sitter::Node;

use super::Unit;

/// The loaded files by path, for following imports.
pub(crate) struct Ctx<'a> {
    by_path: HashMap<&'a str, &'a Unit>,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(units: &'a [Unit]) -> Self {
        Self {
            by_path: units.iter().map(|u| (u.path.as_str(), u)).collect(),
        }
    }
}

pub(crate) fn text<'a>(unit: &'a Unit, node: Node) -> &'a str {
    unit.text.get(node.byte_range()).unwrap_or("")
}

/// The content of a plain string literal node.
pub(crate) fn string_content<'a>(unit: &'a Unit, node: Node) -> &'a str {
    let s = text(unit, node);
    s.get(1..s.len().saturating_sub(1)).unwrap_or("")
}

pub(crate) struct Import {
    pub local: String,
    /// None for a default import
    pub imported: Option<String>,
    pub source: String,
}

pub(crate) fn imports(unit: &Unit) -> Vec<Import> {
    let root = unit.tree.root_node();
    let mut out = Vec::new();
    let mut cur = root.walk();
    for stmt in root.named_children(&mut cur) {
        if stmt.kind() != "import_statement" {
            continue;
        }
        let Some(src) = stmt.child_by_field_name("source") else {
            continue;
        };
        let source = string_content(unit, src).to_string();
        let mut c2 = stmt.walk();
        for clause in stmt.named_children(&mut c2) {
            if clause.kind() == "import_clause" {
                clause_imports(unit, clause, &source, &mut out);
            }
        }
    }
    out
}

fn clause_imports(unit: &Unit, clause: Node, source: &str, out: &mut Vec<Import>) {
    let mut cur = clause.walk();
    for part in clause.named_children(&mut cur) {
        match part.kind() {
            "identifier" => out.push(Import {
                local: text(unit, part).to_string(),
                imported: None,
                source: source.to_string(),
            }),
            "named_imports" => {
                let mut c2 = part.walk();
                for spec in part.named_children(&mut c2) {
                    let Some(name) = spec.child_by_field_name("name") else {
                        continue;
                    };
                    let local = spec.child_by_field_name("alias").unwrap_or(name);
                    out.push(Import {
                        local: text(unit, local).to_string(),
                        imported: Some(text(unit, name).to_string()),
                        source: source.to_string(),
                    });
                }
            }
            _ => {}
        }
    }
}

/// The file a relative import specifier points at, if it is loaded.
pub(crate) fn resolve_source<'a>(ctx: &Ctx<'a>, unit: &Unit, spec: &str) -> Option<&'a Unit> {
    if !spec.starts_with('.') {
        return None;
    }
    let mut segs: Vec<&str> = unit.path.split('/').collect();
    segs.pop();
    for seg in spec.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    let base = segs.join("/");
    // esm-style specifiers name the output extension of a ts file
    let stem = base
        .strip_suffix(".js")
        .or_else(|| base.strip_suffix(".jsx"))
        .unwrap_or(&base);
    for root in [base.as_str(), stem] {
        for ext in [
            "",
            ".ts",
            ".tsx",
            ".js",
            ".jsx",
            "/index.ts",
            "/index.tsx",
            "/index.js",
        ] {
            if let Some(found) = ctx.by_path.get(format!("{root}{ext}").as_str()) {
                return Some(found);
            }
        }
    }
    None
}

/// The value node of a module-level `const name = value`.
fn top_const<'a>(unit: &'a Unit, name: &str, exported_only: bool) -> Option<Node<'a>> {
    let root = unit.tree.root_node();
    let mut cur = root.walk();
    for stmt in root.named_children(&mut cur) {
        let decl = match stmt.kind() {
            "lexical_declaration" if !exported_only => stmt,
            "export_statement" => match stmt.child_by_field_name("declaration") {
                Some(d) if d.kind() == "lexical_declaration" => d,
                _ => continue,
            },
            _ => continue,
        };
        if decl.child(0).is_none_or(|k| k.kind() != "const") {
            continue;
        }
        let mut c2 = decl.walk();
        for d in decl.named_children(&mut c2) {
            let id = d.child_by_field_name("name");
            if d.kind() == "variable_declarator" && id.is_some_and(|n| text(unit, n) == name) {
                return d.child_by_field_name("value");
            }
        }
    }
    None
}

/// The value of the const a name refers to: declared in this file's top
/// level, or imported by name from another loaded file that exports it.
pub(crate) fn find_const<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    name: &str,
) -> Option<(&'a Unit, Node<'a>)> {
    if let Some(v) = top_const(unit, name, false) {
        return Some((unit, v));
    }
    let imp = imports(unit)
        .into_iter()
        .find(|i| i.local == name && i.imported.is_some())?;
    let target = resolve_source(ctx, unit, &imp.source)?;
    let value = top_const(target, imp.imported.as_deref()?, true)?;
    Some((target, value))
}

/// Local names bound to the axios or ky package in a file.
pub(crate) fn clients(unit: &Unit) -> HashMap<String, &'static str> {
    imports(unit)
        .into_iter()
        .filter(|i| i.imported.is_none())
        .filter_map(|i| match i.source.as_str() {
            "axios" => Some((i.local, "axios")),
            "ky" => Some((i.local, "ky")),
            _ => None,
        })
        .collect()
}

/// True when the file declares its own `fetch` (function, variable, import
/// or parameter), so a bare `fetch(...)` is not the global one.
pub(crate) fn fetch_shadowed(unit: &Unit) -> bool {
    let mut cur = unit.tree.walk();
    loop {
        let node = cur.node();
        if node.kind() == "identifier" && text(unit, node) == "fetch" {
            let declares = node.parent().is_some_and(|p| {
                matches!(
                    p.kind(),
                    "import_specifier"
                        | "import_clause"
                        | "required_parameter"
                        | "optional_parameter"
                        | "formal_parameters"
                ) || (matches!(
                    p.kind(),
                    "function_declaration"
                        | "generator_function_declaration"
                        | "variable_declarator"
                ) && p.child_by_field_name("name") == Some(node))
            });
            if declares {
                return true;
            }
        }
        if cur.goto_first_child() {
            continue;
        }
        while !cur.goto_next_sibling() {
            if !cur.goto_parent() {
                return false;
            }
        }
    }
}
