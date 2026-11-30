//! http_routes on express: methods, params, handlers, chaining, receiver checks, robustness.
#[path = "common/http_routes.rs"]
mod routes;

use cortex_agent::{HttpRoute, RouteHandler};
use routes::*;

const HEAD: [&str; 2] = ["import express from \"express\";", "const app = express();"];

fn app_src(body: &[&str]) -> String {
    let mut lines: Vec<&str> = HEAD.to_vec();
    lines.extend_from_slice(body);
    src(&lines)
}

#[test]
fn a_get_route_resolves_its_named_handler() {
    let s = app_src(&["function list(req, res) {}", "app.get(\"/users\", list);"]);
    let got = rows_of(&s, "e_get");
    assert_eq!(got, vec![rr("GET", "/users", Some("list"), "express")]);
}

#[test]
fn every_http_method_is_upper_cased_and_inline_handlers_are_none() {
    let s = app_src(&[
        "app.post(\"/a\", (req, res) => {});",
        "app.put(\"/b\", function (req, res) {});",
        "app.patch(\"/c\", (req, res) => {});",
        "app.delete(\"/d\", (req, res) => {});",
        "app.head(\"/e\", (req, res) => {});",
        "app.options(\"/f\", (req, res) => {});",
    ]);
    let got = rows_of(&s, "e_methods");
    let want = vec![
        rr("POST", "/a", None, "express"),
        rr("PUT", "/b", None, "express"),
        rr("PATCH", "/c", None, "express"),
        rr("DELETE", "/d", None, "express"),
        rr("HEAD", "/e", None, "express"),
        rr("OPTIONS", "/f", None, "express"),
    ];
    assert_eq!(got, want);
}

#[test]
fn app_all_accepts_any_method() {
    let s = app_src(&["function h(req, res) {}", "app.all(\"/x\", h);"]);
    let got = rows_of(&s, "e_all");
    assert_eq!(got, vec![rr("ANY", "/x", Some("h"), "express")]);
}

#[test]
fn params_and_wildcards_become_placeholders() {
    let s = app_src(&[
        "app.get(\"/users/:id\", (q, s) => {});",
        "app.get(\"/opt/:id?\", (q, s) => {});",
        "app.get(\"/num/:id(\\\\d+)\", (q, s) => {});",
        "app.get(\"/files/*\", (q, s) => {});",
        "app.get(\"/q/:a/x/:b/?k=1\", (q, s) => {});",
    ]);
    let got: Vec<String> = rows_of(&s, "e_params").into_iter().map(|r| r.1).collect();
    let want = ["/users/{}", "/opt/{}", "/num/{}", "/files/{}", "/q/{}/x/{}"];
    assert_eq!(got, want);
}

#[test]
fn the_handler_is_the_last_function_argument() {
    let s = app_src(&[
        "function auth(req, res, next) {}",
        "function handler(req, res) {}",
        "app.get(\"/a\", auth, handler);",
    ]);
    let got = rows_of(&s, "e_last");
    assert_eq!(got, vec![rr("GET", "/a", Some("handler"), "express")]);
}

#[test]
fn an_array_of_paths_yields_one_route_per_path() {
    let s = app_src(&["function h(req, res) {}", "app.get([\"/a\", \"/b\"], h);"]);
    let got = rows_of(&s, "e_array");
    let want = vec![
        rr("GET", "/a", Some("h"), "express"),
        rr("GET", "/b", Some("h"), "express"),
    ];
    assert_eq!(got, want);
}

#[test]
fn app_use_is_not_a_route() {
    let s = app_src(&[
        "function mw(req, res, next) {}",
        "app.use(\"/x\", mw);",
        "app.use(mw);",
    ]);
    assert_eq!(rows_of(&s, "e_use"), vec![]);
}

#[test]
fn receivers_that_are_not_express_apps_are_not_reported() {
    let s = app_src(&[
        "import axios from \"axios\";",
        "const cache = new Map();",
        "const router = makeRouter();",
        "cache.get(\"/x\");",
        "cache.get(\"k\");",
        "axios.get(\"/x\");",
        "router.get(\"/y\", (q, s) => {});",
        "other.get(\"/z\", (q, s) => {});",
    ]);
    assert_eq!(rows_of(&s, "e_receivers"), vec![]);
}

#[test]
fn require_style_express_is_recognized() {
    let s = src(&[
        "const express = require(\"express\");",
        "const app = express();",
        "app.get(\"/r\", (q, s) => {});",
    ]);
    let got = rows_of(&s, "e_require");
    assert_eq!(got, vec![rr("GET", "/r", None, "express")]);
}

#[test]
fn express_router_and_a_bare_router_import_are_recognized() {
    let s = src(&[
        "import express, { Router } from \"express\";",
        "const a = express.Router();",
        "const b = Router();",
        "a.get(\"/a\", (q, s) => {});",
        "b.get(\"/b\", (q, s) => {});",
    ]);
    let got = rows_of(&s, "e_routers");
    let want = vec![
        rr("GET", "/a", None, "express"),
        rr("GET", "/b", None, "express"),
    ];
    assert_eq!(got, want);
}

#[test]
fn route_chains_yield_a_route_per_method() {
    let s = app_src(&[
        "function a(req, res) {}",
        "function b(req, res) {}",
        "function h(req, res) {}",
        "function d(req, res) {}",
        "app.route(\"/x\").get(a).post(b);",
        "const r = express.Router();",
        "r.route(\"/users/:id\").put(h).delete(d);",
    ]);
    let got = rows_of(&s, "e_chain");
    let want = vec![
        rr("GET", "/x", Some("a"), "express"),
        rr("POST", "/x", Some("b"), "express"),
        rr("PUT", "/users/{}", Some("h"), "express"),
        rr("DELETE", "/users/{}", Some("d"), "express"),
    ];
    assert_eq!(got, want);
}

#[test]
fn positions_point_at_the_receiver_and_the_handler_definition() {
    let s = src(&[
        "import express from \"express\";",
        "const app = express();",
        "function list(req, res) {}",
        "app.get(\"/users\", list);",
        "if (true) {",
        "  app.post(\"/x\", list);",
        "}",
    ]);
    let (got, root) = full(&[("src/a.ts", &s)], "e_pos");
    let path = root.join("src/a.ts").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(&root);
    let handler = Some(RouteHandler {
        name: "list".to_string(),
        path: path.clone(),
        line: 3,
        column: 10,
    });
    let route = |method: &str, t: &str, line, column| HttpRoute {
        method: method.to_string(),
        path_template: t.to_string(),
        handler: handler.clone(),
        path: path.clone(),
        line,
        column,
        framework: "express".to_string(),
    };
    let want = vec![route("GET", "/users", 4, 1), route("POST", "/x", 6, 3)];
    assert_eq!(got, want);
}

#[test]
fn js_jsx_ts_and_tsx_files_all_work() {
    let files: Vec<(String, String)> = ["js", "jsx", "ts", "tsx"]
        .iter()
        .map(|e| {
            let s = app_src(&[&format!("app.get(\"/{e}\", (q, s) => {{}});")]);
            (format!("src/a.{e}"), s)
        })
        .collect();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let got: Vec<String> = rows(&refs, "e_exts").into_iter().map(|r| r.1).collect();
    assert_eq!(got, ["/js", "/jsx", "/ts", "/tsx"]);
}

#[test]
fn two_loads_give_the_same_ordered_routes() {
    let s = app_src(&[
        "app.get(\"/b\", (q, s) => {});",
        "app.get(\"/a\", (q, s) => {});",
    ]);
    let files = [("src/z.ts", s.as_str()), ("src/a.ts", s.as_str())];
    let strip = |v: Vec<HttpRoute>| -> Vec<(String, usize, usize)> {
        v.into_iter()
            .map(|r| (r.path_template, r.line, r.column))
            .collect()
    };
    let one = strip(full(&files, "e_det").0);
    let two = strip(full(&files, "e_det").0);
    assert_eq!(one, two);
    assert_eq!(one.len(), 4);
}

#[test]
fn a_syntax_error_in_one_file_does_not_hide_other_files() {
    let good = app_src(&["app.get(\"/ok\", (q, s) => {});"]);
    let files = [
        ("src/a.ts", "app.get(\"/x\", ((( ;\nconst = = ;\n"),
        ("src/b.ts", good.as_str()),
    ];
    let got: Vec<String> = rows(&files, "e_syntax").into_iter().map(|r| r.1).collect();
    assert!(got.contains(&"/ok".to_string()), "got {got:?}");
}

#[test]
fn non_js_files_and_files_outside_root_are_ignored() {
    let s = app_src(&["app.get(\"/x\", (q, s) => {});"]);
    let files = [
        ("src/a/x.ts", s.as_str()),
        ("src/b/y.ts", s.as_str()),
        ("notes.txt", s.as_str()),
        ("README.md", s.as_str()),
    ];
    let (agent, root) = load(&files, "e_root");
    let sub = root.join("src/a");
    let got = agent.http_routes(sub.to_str().unwrap());
    let all = agent.http_routes(root.to_str().unwrap());
    let _ = std::fs::remove_dir_all(&root);
    let paths: Vec<String> = got.iter().map(|r| r.path.clone()).collect();
    assert_eq!(paths, vec![sub.join("x.ts").to_str().unwrap().to_string()]);
    assert_eq!(all.len(), 2);
}
