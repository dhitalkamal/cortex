//! go file facts the http detector needs: the local name of `net/http`, the
//! names bound to an `http.Client`, and package-level constants, which may
//! sit in any file of the same directory and package. Everything is read off
//! the syntax tree; an odd shape means "not found".

use std::collections::{BTreeMap, HashSet};

use tree_sitter::Node;

use super::{nodes_of_kind, text, Unit};

/// The loaded files grouped by directory, for same-package lookups.
pub(crate) struct Ctx<'a> {
    by_dir: BTreeMap<&'a str, Vec<&'a Unit>>,
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(units: &'a [Unit]) -> Self {
        let mut by_dir: BTreeMap<&str, Vec<&Unit>> = BTreeMap::new();
        for u in units {
            by_dir.entry(dir_of(&u.path)).or_default().push(u);
        }
        for files in by_dir.values_mut() {
            files.sort_by(|a, b| a.path.cmp(&b.path));
        }
        Self { by_dir }
    }
}

impl<'a> Ctx<'a> {
    /// `unit` first, then the other files of its directory and package.
    pub(crate) fn package_files(&self, unit: &'a Unit) -> Vec<&'a Unit> {
        let mut out = vec![unit];
        if let (Some(pkg), Some(files)) = (package_name(unit), self.by_dir.get(dir_of(&unit.path)))
        {
            out.extend(
                files
                    .iter()
                    .copied()
                    .filter(|u| u.path != unit.path && package_name(u) == Some(pkg)),
            );
        }
        out
    }
}

fn package_name(unit: &Unit) -> Option<&str> {
    let root = unit.tree.root_node();
    let mut cur = root.walk();
    let clause = root
        .named_children(&mut cur)
        .find(|n| n.kind() == "package_clause")?;
    Some(text(unit, clause.named_child(0)?))
}

/// The value of a package-level `const name = value`, looked up in this file
/// first and then in the other files of the same directory and package.
pub(crate) fn find_const<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    name: &str,
) -> Option<(&'a Unit, Node<'a>)> {
    if let Some(v) = top_const(unit, name) {
        return Some((unit, v));
    }
    let pkg = package_name(unit)?;
    ctx.by_dir
        .get(dir_of(&unit.path))?
        .iter()
        .filter(|u| u.path != unit.path && package_name(u) == Some(pkg))
        .find_map(|u| Some((*u, top_const(u, name)?)))
}

fn top_const<'a>(unit: &'a Unit, name: &str) -> Option<Node<'a>> {
    let root = unit.tree.root_node();
    let mut cur = root.walk();
    for decl in root.named_children(&mut cur) {
        if decl.kind() != "const_declaration" {
            continue;
        }
        let mut c2 = decl.walk();
        for spec in decl.named_children(&mut c2) {
            if spec.kind() != "const_spec" {
                continue;
            }
            let mut c3 = spec.walk();
            let names: Vec<Node> = spec.children_by_field_name("name", &mut c3).collect();
            let Some(i) = names.iter().position(|n| text(unit, *n) == name) else {
                continue;
            };
            // `const a, b = x, y` pairs by position; iota and omitted values
            // have no value node and are not constants we can read
            return spec.child_by_field_name("value")?.named_child(i);
        }
    }
    None
}

/// The local name `net/http` is imported as, if it is imported.
pub(crate) fn http_name(unit: &Unit) -> Option<String> {
    for spec in nodes_of_kind(unit, "import_spec") {
        let path = spec.child_by_field_name("path")?;
        if text(unit, path).trim_matches('"') != "net/http" {
            continue;
        }
        return match spec.child_by_field_name("name") {
            Some(alias) => Some(text(unit, alias).to_string()),
            None => Some("http".to_string()),
        };
    }
    None
}

fn is_client_type(unit: &Unit, ty: Node, pkg: &str) -> bool {
    let ty = if ty.kind() == "pointer_type" {
        match ty.named_child(0) {
            Some(t) => t,
            None => return false,
        }
    } else {
        ty
    };
    ty.kind() == "qualified_type"
        && ty
            .child_by_field_name("package")
            .is_some_and(|p| text(unit, p) == pkg)
        && ty
            .child_by_field_name("name")
            .is_some_and(|n| text(unit, n) == "Client")
}

/// `&http.Client{...}` or `http.Client{...}` or `new(http.Client)`.
fn is_client_value(unit: &Unit, value: Node, pkg: &str) -> bool {
    match value.kind() {
        "unary_expression" => value
            .child_by_field_name("operand")
            .is_some_and(|o| is_client_value(unit, o, pkg)),
        "composite_literal" => value
            .child_by_field_name("type")
            .is_some_and(|t| is_client_type(unit, t, pkg)),
        "call_expression" => {
            let f = value.child_by_field_name("function");
            let arg = value
                .child_by_field_name("arguments")
                .and_then(|a| a.named_child(0));
            f.is_some_and(|f| text(unit, f) == "new")
                && arg.is_some_and(|a| is_client_type(unit, a, pkg))
        }
        _ => false,
    }
}

/// Names bound to an `http.Client`: `c := &http.Client{}`, `var c http.Client`
/// and parameters typed `http.Client` or `*http.Client`. A name bound to a
/// client in one place and something else elsewhere is still taken, as scopes
/// are not tracked; the call must also look like an http request.
pub(crate) fn client_names(unit: &Unit, pkg: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for decl in nodes_of_kind(unit, "short_var_declaration") {
        let (Some(l), Some(r)) = (
            decl.child_by_field_name("left"),
            decl.child_by_field_name("right"),
        ) else {
            continue;
        };
        if l.named_child_count() != r.named_child_count() {
            continue;
        }
        for i in 0..l.named_child_count() {
            let (Some(n), Some(v)) = (l.named_child(i), r.named_child(i)) else {
                continue;
            };
            if n.kind() == "identifier" && is_client_value(unit, v, pkg) {
                out.insert(text(unit, n).to_string());
            }
        }
    }
    for kind in ["var_spec", "parameter_declaration"] {
        for spec in nodes_of_kind(unit, kind) {
            let Some(ty) = spec.child_by_field_name("type") else {
                continue;
            };
            if !is_client_type(unit, ty, pkg) {
                continue;
            }
            let mut cur = spec.walk();
            for n in spec.children_by_field_name("name", &mut cur) {
                out.insert(text(unit, n).to_string());
            }
        }
    }
    out
}
