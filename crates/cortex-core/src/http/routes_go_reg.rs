//! The argument side of go route registrations: which method names a
//! receiver kind accepts, how a pattern splits into method and path, and how
//! a handler argument resolves to a definition in the same package.

use tree_sitter::Node;

use super::go_scope::Ctx;
use super::url::{route_template, Part};
use super::{text, RouteHandler, Unit};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Std,
    Gin,
    Chi,
}

impl Kind {
    pub(super) fn framework(self) -> &'static str {
        match self {
            Kind::Std => "net/http",
            Kind::Gin => "gin",
            Kind::Chi => "chi",
        }
    }
}

/// Where a registration takes its method from.
pub(super) enum Method {
    Fixed(String),
    /// the first argument is the method
    Arg0,
    /// a go 1.22 pattern: "METHOD /path" or just "/path"
    Pattern,
}

const VERBS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// The method source and the index of the path argument for a call of
/// `name` on a receiver of `kind`; None when it is not a registration.
pub(super) fn spec(kind: Kind, name: &str) -> Option<(Method, usize)> {
    let any = || Method::Fixed("ANY".to_string());
    match (kind, name) {
        (Kind::Std, "HandleFunc" | "Handle") => Some((Method::Pattern, 0)),
        (Kind::Gin, "Any") => Some((any(), 0)),
        (Kind::Gin, "Handle") => Some((Method::Arg0, 1)),
        (Kind::Gin, n) if VERBS.contains(&n) => Some((Method::Fixed(n.to_string()), 0)),
        (Kind::Chi, "Method") => Some((Method::Arg0, 1)),
        (Kind::Chi, "HandleFunc" | "Handle") => Some((any(), 0)),
        (Kind::Chi, n) => {
            let up = n.to_uppercase();
            let verb = VERBS.contains(&up.as_str()) || up == "CONNECT" || up == "TRACE";
            let cased = n.chars().skip(1).all(|c| c.is_lowercase());
            (verb && cased).then_some((Method::Fixed(up), 0))
        }
        _ => None,
    }
}

/// Method and template of a go 1.22 pattern. A host-prefixed pattern, or one
/// whose path does not start with a slash, is not tracked.
pub(super) fn split_pattern(pattern: &str) -> Option<(String, String)> {
    let (method, path) = match pattern.split_once(' ') {
        Some((m, p)) => (m.to_uppercase(), p.trim_start()),
        None => ("ANY".to_string(), pattern),
    };
    if !path.starts_with('/') {
        return None;
    }
    // `{$}` anchors the end of the path; it is not a parameter
    let path = path.strip_suffix("{$}").unwrap_or(path);
    let template = route_template(&[Part::Lit(path.to_string())])?;
    Some((method, template))
}

/// gin writes a catch-all as `*name`; the shared parameter rules only know a
/// bare `*`, so the name is dropped.
pub(super) fn bare_wildcards(parts: Vec<Part>) -> Vec<Part> {
    parts
        .into_iter()
        .map(|p| match p {
            Part::Lit(s) => Part::Lit(
                s.split('/')
                    .map(|seg| if seg.starts_with('*') { "*" } else { seg })
                    .collect::<Vec<_>>()
                    .join("/"),
            ),
            hole => hole,
        })
        .collect()
}

fn name_of<'a>(unit: &'a Unit, arg: Node<'a>, http: Option<&str>) -> Option<(&'a str, bool)> {
    let mut node = arg;
    // `http.HandlerFunc(list)` wraps the function; unwrap a few levels
    for _ in 0..4 {
        match node.kind() {
            "identifier" => return Some((text(unit, node), false)),
            "selector_expression" => {
                let field = node.child_by_field_name("field")?;
                return Some((text(unit, field), true));
            }
            "parenthesized_expression" => node = node.named_child(0)?,
            "call_expression" => {
                let f = node.child_by_field_name("function")?;
                let conv = f.kind() == "selector_expression"
                    && f.child_by_field_name("operand")
                        .is_some_and(|o| Some(text(unit, o)) == http)
                    && f.child_by_field_name("field")
                        .is_some_and(|n| text(unit, n) == "HandlerFunc");
                if !conv {
                    return None;
                }
                node = node.child_by_field_name("arguments")?.named_child(0)?;
            }
            _ => return None,
        }
    }
    None
}

/// The function (`list`) or method value (`s.list`) a handler argument names,
/// found in this file or the package's other files.
pub(super) fn handler<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    http: Option<&str>,
    arg: Node<'a>,
) -> Option<RouteHandler> {
    let (name, is_method) = name_of(unit, arg, http)?;
    let wanted = if is_method {
        "method_declaration"
    } else {
        "function_declaration"
    };
    for file in ctx.package_files(unit) {
        let root = file.tree.root_node();
        let mut cur = root.walk();
        for decl in root.named_children(&mut cur) {
            let Some(n) = decl.child_by_field_name("name") else {
                continue;
            };
            if decl.kind() == wanted && text(file, n) == name {
                let at = n.start_position();
                return Some(RouteHandler {
                    name: name.to_string(),
                    path: file.path.clone(),
                    line: at.row + 1,
                    column: at.column + 1,
                });
            }
        }
    }
    None
}
