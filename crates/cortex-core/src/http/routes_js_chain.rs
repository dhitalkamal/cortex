//! Walking one call chain on a known app or router: verbs, `route(..)`
//! chains, `use`/`route` mounts. Adds routes and mount edges to the model
//! built in `routes_js`.

use tree_sitter::Node;

use super::js_scope::text;
use super::routes_js::Model;
use super::routes_js_model::pos;
use super::{HttpRoute, Unit};

const VERBS: [&str; 7] = ["get", "post", "put", "patch", "delete", "head", "options"];

pub(super) fn is_chain_top(call: Node) -> bool {
    let Some(p) = call.parent() else {
        return true;
    };
    let inner = p.kind() == "member_expression" && p.child_by_field_name("object") == Some(call);
    let called = p.parent().is_some_and(|g| {
        g.kind() == "call_expression" && g.child_by_field_name("function") == Some(p)
    });
    !(inner && called)
}

fn call_args(call: Node) -> Vec<Node> {
    let Some(args) = call
        .child_by_field_name("arguments")
        .filter(|a| a.kind() == "arguments")
    else {
        return Vec::new();
    };
    let mut cur = args.walk();
    args.named_children(&mut cur)
        .filter(|a| a.kind() != "comment")
        .collect()
}

fn is_str(node: Node) -> bool {
    matches!(node.kind(), "string" | "template_string")
}

impl<'a> Model<'a> {
    fn mount(&mut self, fi: usize, parent: usize, prefix: Option<Node<'a>>, rest: &[Node<'a>]) {
        let mut prefixes = prefix.map(|p| self.paths_of(fi, p)).unwrap_or_default();
        if prefixes.is_empty() {
            prefixes.push(String::new());
        }
        for arg in rest {
            let Some(child) = self.node_ref(fi, *arg).filter(|c| *c != parent) else {
                continue;
            };
            for p in &prefixes {
                self.mounts.mount(parent, child, p.clone());
            }
        }
    }

    fn use_call(&mut self, fi: usize, node: usize, args: &[Node<'a>]) {
        match args {
            [] => {}
            [first, ..] if self.node_ref(fi, *first).is_some() => self.mount(fi, node, None, args),
            [first, rest @ ..] if !rest.is_empty() => self.mount(fi, node, Some(*first), rest),
            _ => {}
        }
    }

    fn emit(
        &mut self,
        fi: usize,
        node: usize,
        top: Node<'a>,
        methods: &[String],
        paths: &[String],
        handlers: &[Node<'a>],
    ) {
        // `app.get("name")` reads a setting; a route needs something to run
        let Some(last) = handlers.last() else {
            return;
        };
        let handler = self.handler(fi, *last);
        let (line, column) = pos(top);
        for path in paths {
            for method in methods {
                self.mounts.route(
                    node,
                    HttpRoute {
                        method: method.clone(),
                        path_template: path.clone(),
                        handler: handler.clone(),
                        path: self.units[fi].path.clone(),
                        line,
                        column,
                        framework: self.fw[node].to_string(),
                    },
                );
            }
        }
    }

    pub(super) fn chain(&mut self, fi: usize, top: Node<'a>) {
        let units = self.units;
        let unit = &units[fi];
        let mut links: Vec<(&str, Vec<Node<'a>>)> = Vec::new();
        let mut cur = top;
        while cur.kind() == "call_expression" {
            let Some(func) = cur.child_by_field_name("function") else {
                return;
            };
            let (Some(obj), Some(prop)) = (
                func.child_by_field_name("object"),
                func.child_by_field_name("property"),
            ) else {
                return;
            };
            if func.kind() != "member_expression" {
                return;
            }
            links.push((text(unit, prop), call_args(cur)));
            cur = obj;
        }
        if cur.kind() != "identifier" {
            return;
        }
        let Some(node) = self.resolve_ref(fi, text(unit, cur)) else {
            return;
        };
        let fw = self.fw[node];
        let mut route_paths: Option<Vec<String>> = None;
        for (method, args) in links.into_iter().rev() {
            match method {
                "route" if fw == "hono" => {
                    if let [prefix, rest @ ..] = args.as_slice() {
                        self.mount(fi, node, Some(*prefix), rest);
                    }
                }
                "route" => route_paths = args.first().map(|a| self.paths_of(fi, *a)),
                "use" => self.use_call(fi, node, &args),
                "all" | "on" | "get" | "post" | "put" | "patch" | "delete" | "head" | "options" => {
                    self.verb(fi, node, top, method, &args, route_paths.as_deref());
                }
                _ => {}
            }
        }
    }

    fn verb(
        &mut self,
        fi: usize,
        node: usize,
        top: Node<'a>,
        method: &str,
        args: &[Node<'a>],
        route_paths: Option<&[String]>,
    ) {
        let units = self.units;
        let unit = &units[fi];
        if let Some(paths) = route_paths {
            if let Some(m) = verb_name(method) {
                self.emit(fi, node, top, &[m], paths, args);
            }
            return;
        }
        if method == "on" {
            // hono: app.on("GET", "/path", handler)
            if self.fw[node] != "hono" || args.len() < 3 {
                return;
            }
            let methods = strings_of(unit, args[0]);
            let paths = self.paths_of(fi, args[1]);
            self.emit(fi, node, top, &methods, &paths, &args[2..]);
            return;
        }
        let Some(m) = verb_name(method) else {
            return;
        };
        // koa named routes: router.get("name", "/path", handler)
        let at = usize::from(self.fw[node] == "koa-router" && args.len() >= 3 && is_str(args[1]));
        let Some(path_arg) = args.get(at) else {
            return;
        };
        let paths = self.paths_of(fi, *path_arg);
        self.emit(fi, node, top, &[m], &paths, &args[at + 1..]);
    }
}

fn verb_name(method: &str) -> Option<String> {
    if method == "all" {
        return Some("ANY".to_string());
    }
    VERBS.contains(&method).then(|| method.to_uppercase())
}

/// Upper-cased text of a string literal, or of each string in an array.
fn strings_of(unit: &Unit, node: Node) -> Vec<String> {
    let one = |n: Node| {
        let s = text(unit, n);
        s.get(1..s.len().saturating_sub(1))
            .unwrap_or("")
            .to_uppercase()
    };
    if node.kind() == "array" {
        let mut cur = node.walk();
        return node
            .named_children(&mut cur)
            .filter(|n| n.kind() == "string")
            .map(one)
            .collect();
    }
    if node.kind() == "string" {
        return vec![one(node)];
    }
    Vec::new()
}
