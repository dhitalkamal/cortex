//! Next.js file-based routes: app router `route.ts` files (one route per
//! exported http method) and pages router `pages/api` files (the default
//! export, any method). The route path comes from the file path.

use tree_sitter::Node;

use super::js_scope::text;
use super::routes_js_model::{local_def, pos};
use super::url::route_template;
use super::url::Part;
use super::{HttpRoute, RouteHandler, Unit};

const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// Routes of every next.js route file in `units`.
pub fn detect_next(units: &[Unit]) -> Vec<HttpRoute> {
    units.iter().flat_map(next_file).collect()
}

fn next_file(unit: &Unit) -> Vec<HttpRoute> {
    let norm = unit.path.replace('\\', "/");
    let mut segs: Vec<&str> = norm.split('/').collect();
    let Some(file) = segs.pop() else {
        return Vec::new();
    };
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return Vec::new();
    };
    if !matches!(ext, "ts" | "tsx" | "js" | "jsx") {
        return Vec::new();
    }
    // the nearest app/pages directory: a project can sit under one by name
    if stem == "route" {
        if let Some(i) = segs.iter().rposition(|s| *s == "app") {
            let dirs: Vec<&str> = segs[i + 1..]
                .iter()
                .copied()
                .filter(|s| !is_group(s))
                .collect();
            return app_routes(unit, &dirs);
        }
    }
    if let Some(i) = segs.iter().rposition(|s| *s == "pages") {
        let mut rest: Vec<&str> = segs[i + 1..].to_vec();
        if rest.first() == Some(&"api") {
            if stem != "index" {
                rest.push(stem);
            }
            return pages_route(unit, &rest);
        }
    }
    Vec::new()
}

/// `(group)` folders and `@slot` folders are not part of the url.
fn is_group(seg: &str) -> bool {
    (seg.starts_with('(') && seg.ends_with(')')) || seg.starts_with('@')
}

fn template(segs: &[&str]) -> Option<String> {
    route_template(&[Part::Lit(format!("/{}", segs.join("/")))])
}

fn handler(unit: &Unit, name: Node) -> RouteHandler {
    let (line, column) = pos(name);
    RouteHandler {
        name: text(unit, name).to_string(),
        path: unit.path.clone(),
        line,
        column,
    }
}

fn route(
    unit: &Unit,
    method: &str,
    path: &str,
    at: Node,
    h: Option<RouteHandler>,
    fw: &str,
) -> HttpRoute {
    let (line, column) = pos(at);
    HttpRoute {
        method: method.to_string(),
        path_template: path.to_string(),
        handler: h,
        path: unit.path.clone(),
        line,
        column,
        framework: fw.to_string(),
    }
}

fn app_routes(unit: &Unit, dirs: &[&str]) -> Vec<HttpRoute> {
    let Some(path) = template(dirs) else {
        return Vec::new();
    };
    let root = unit.tree.root_node();
    let mut names: Vec<Node> = Vec::new();
    let mut cur = root.walk();
    for stmt in root.named_children(&mut cur) {
        if stmt.kind() != "export_statement" {
            continue;
        }
        if let Some(decl) = stmt.child_by_field_name("declaration") {
            declared_names(decl, &mut names);
        }
        let mut c2 = stmt.walk();
        for clause in stmt
            .named_children(&mut c2)
            .filter(|c| c.kind() == "export_clause")
        {
            let mut c3 = clause.walk();
            for spec in clause.named_children(&mut c3) {
                let exported = spec
                    .child_by_field_name("alias")
                    .or(spec.child_by_field_name("name"));
                names.extend(exported);
            }
        }
    }
    names
        .into_iter()
        .filter(|n| METHODS.contains(&text(unit, *n)))
        .map(|n| {
            route(
                unit,
                text(unit, n),
                &path,
                n,
                Some(handler(unit, n)),
                "next-app",
            )
        })
        .collect()
}

fn declared_names<'a>(decl: Node<'a>, out: &mut Vec<Node<'a>>) {
    match decl.kind() {
        "function_declaration" | "generator_function_declaration" => {
            out.extend(decl.child_by_field_name("name"));
        }
        "lexical_declaration" | "variable_declaration" => {
            let mut cur = decl.walk();
            for d in decl.named_children(&mut cur) {
                let name = d
                    .child_by_field_name("name")
                    .filter(|n| n.kind() == "identifier");
                out.extend(name);
            }
        }
        _ => {}
    }
}

fn pages_route(unit: &Unit, segs: &[&str]) -> Vec<HttpRoute> {
    let Some(path) = template(segs) else {
        return Vec::new();
    };
    let root = unit.tree.root_node();
    let mut cur = root.walk();
    for stmt in root.named_children(&mut cur) {
        let is_default = stmt.kind() == "export_statement"
            && (0..stmt.child_count())
                .any(|i| stmt.child(i).is_some_and(|c| c.kind() == "default"));
        if !is_default {
            continue;
        }
        let name = match (
            stmt.child_by_field_name("declaration"),
            stmt.child_by_field_name("value"),
        ) {
            (Some(d), _) => d.child_by_field_name("name"),
            (None, Some(v)) if v.kind() == "identifier" => local_def(unit, text(unit, v)),
            _ => None,
        };
        let h = name.map(|n| handler(unit, n));
        return vec![route(unit, "ANY", &path, stmt, h, "next-pages")];
    }
    Vec::new()
}
