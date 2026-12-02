//! http_routes on fastapi: methods, path params, routers, include_router prefixes, websockets.
#[path = "common/http_routes.rs"]
mod routes;

use cortex_agent::{HttpRoute, RouteHandler};
use routes::*;

const HEAD: [&str; 2] = ["from fastapi import FastAPI, APIRouter", "app = FastAPI()"];

fn app_src(body: &[&str]) -> String {
    let mut lines: Vec<&str> = HEAD.to_vec();
    lines.extend_from_slice(body);
    src(&lines)
}

fn fa(m: &str, t: &str, h: &str) -> Row {
    rr(m, t, Some(h), "fastapi")
}

fn one(source: &str, tag: &str) -> Vec<Row> {
    rows(&[("main.py", source)], tag)
}

#[test]
fn a_get_route_resolves_the_decorated_def_with_placeholders() {
    let s = app_src(&[
        "@app.get(\"/items/{item_id}\")",
        "def read(item_id: int):",
        "    pass",
    ]);
    assert_eq!(one(&s, "a_get"), vec![fa("GET", "/items/{}", "read")]);
}

#[test]
fn every_method_decorator_is_upper_cased() {
    let mut body = Vec::new();
    for m in ["post", "put", "patch", "delete", "head", "options"] {
        body.push(format!("@app.{m}(\"/{m}\")"));
        body.push(format!("def h_{m}():"));
        body.push("    pass".to_string());
    }
    let refs: Vec<&str> = body.iter().map(String::as_str).collect();
    let want = vec![
        fa("POST", "/post", "h_post"),
        fa("PUT", "/put", "h_put"),
        fa("PATCH", "/patch", "h_patch"),
        fa("DELETE", "/delete", "h_delete"),
        fa("HEAD", "/head", "h_head"),
        fa("OPTIONS", "/options", "h_options"),
    ];
    assert_eq!(one(&app_src(&refs), "a_methods"), want);
}

#[test]
fn api_route_yields_one_route_per_method() {
    let s = app_src(&[
        "@app.api_route(\"/x\", methods=[\"GET\", \"POST\"])",
        "def x():",
        "    pass",
    ]);
    let want = vec![fa("GET", "/x", "x"), fa("POST", "/x", "x")];
    assert_eq!(one(&s, "a_api"), want);
}

#[test]
fn async_handlers_and_path_converters_work() {
    let s = app_src(&[
        "@app.get(\"/files/{file_path:path}\")",
        "async def read(file_path: str):",
        "    pass",
    ]);
    assert_eq!(one(&s, "a_async"), vec![fa("GET", "/files/{}", "read")]);
}

#[test]
fn websockets_are_not_http_routes() {
    let s = app_src(&["@app.websocket(\"/ws\")", "async def ws(sock):", "    pass"]);
    assert_eq!(one(&s, "a_ws"), vec![]);
}

#[test]
fn a_router_prefix_applies_and_include_router_prefix_composes() {
    let s = app_src(&[
        "router = APIRouter(prefix=\"/items\")",
        "@router.get(\"/{id}\")",
        "def read(id: int):",
        "    pass",
        "other = APIRouter()",
        "@other.get(\"/o\")",
        "def o():",
        "    pass",
        "app.include_router(router, prefix=\"/v1\")",
        "app.include_router(other)",
    ]);
    let want = vec![fa("GET", "/v1/items/{}", "read"), fa("GET", "/o", "o")];
    assert_eq!(one(&s, "a_router"), want);
}

#[test]
fn a_router_without_include_keeps_its_own_prefix() {
    let s = app_src(&[
        "router = APIRouter(prefix=\"/items\")",
        "@router.post(\"/\")",
        "def make():",
        "    pass",
    ]);
    assert_eq!(one(&s, "a_noinc"), vec![fa("POST", "/items", "make")]);
}

#[test]
fn a_router_imported_from_another_file_is_resolved() {
    let main = src(&[
        "from fastapi import FastAPI",
        "from routers.items import router",
        "app = FastAPI()",
        "app.include_router(router, prefix=\"/v1\")",
    ]);
    let items = src(&[
        "from fastapi import APIRouter",
        "router = APIRouter(prefix=\"/items\")",
        "@router.get(\"/{id}\")",
        "def read(id: int):",
        "    pass",
    ]);
    let files = [
        ("main.py", main.as_str()),
        ("routers/__init__.py", ""),
        ("routers/items.py", items.as_str()),
    ];
    assert_eq!(
        rows(&files, "a_import"),
        vec![fa("GET", "/v1/items/{}", "read")]
    );
}

#[test]
fn positions_cover_the_decorator_and_the_async_def_name() {
    let s = app_src(&["@app.get(\"/a\")", "async def a():", "    pass"]);
    let (got, root) = full(&[("main.py", &s)], "a_pos");
    let path = root.join("main.py").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(&root);
    let handler = Some(RouteHandler {
        name: "a".to_string(),
        path: path.clone(),
        line: 4,
        column: 11,
    });
    let want = vec![HttpRoute {
        method: "GET".to_string(),
        path_template: "/a".to_string(),
        handler,
        path,
        line: 3,
        column: 1,
        framework: "fastapi".to_string(),
    }];
    assert_eq!(got, want);
}
