//! http_routes on hono and koa-router: methods, mounting, base paths, prefixes.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

fn hono(body: &[&str]) -> String {
    let mut lines = vec!["import { Hono } from \"hono\";", "const app = new Hono();"];
    lines.extend_from_slice(body);
    src(&lines)
}

fn koa(body: &[&str]) -> String {
    let mut lines = vec!["import Router from \"@koa/router\";"];
    lines.extend_from_slice(body);
    src(&lines)
}

#[test]
fn hono_methods_on_and_all_are_routes() {
    let s = hono(&[
        "function h(c) {}",
        "app.get(\"/x\", (c) => c.text(\"hi\"));",
        "app.post(\"/y\", h);",
        "app.on(\"GET\", \"/z\", h);",
        "app.all(\"/w\", h);",
    ]);
    let got = rows_of(&s, "h_basic");
    let want = vec![
        rr("GET", "/x", None, "hono"),
        rr("POST", "/y", Some("h"), "hono"),
        rr("GET", "/z", Some("h"), "hono"),
        rr("ANY", "/w", Some("h"), "hono"),
    ];
    assert_eq!(got, want);
}

#[test]
fn hono_params_become_placeholders() {
    let s = hono(&["app.get(\"/u/:id\", (c) => c.text(\"\"));"]);
    assert_eq!(
        rows_of(&s, "h_param"),
        vec![rr("GET", "/u/{}", None, "hono")]
    );
}

#[test]
fn hono_chained_registrations_yield_two_routes() {
    let s = hono(&["app.get(\"/a\", (c) => c.text(\"\")).post(\"/b\", (c) => c.text(\"\"));"]);
    let got = rows_of(&s, "h_chain");
    let want = vec![
        rr("GET", "/a", None, "hono"),
        rr("POST", "/b", None, "hono"),
    ];
    assert_eq!(got, want);
}

#[test]
fn hono_route_mounts_a_sub_app_from_the_same_file() {
    let s = hono(&[
        "const sub = new Hono();",
        "sub.get(\"/x\", (c) => c.text(\"\"));",
        "app.route(\"/api\", sub);",
    ]);
    assert_eq!(
        rows_of(&s, "h_mount"),
        vec![rr("GET", "/api/x", None, "hono")]
    );
}

#[test]
fn hono_route_mounts_a_sub_app_from_another_file() {
    let sub = src(&[
        "import { Hono } from \"hono\";",
        "export const sub = new Hono();",
        "sub.get(\"/x\", (c) => c.text(\"\"));",
    ]);
    let main = hono(&[
        "import { sub } from \"./sub\";",
        "app.route(\"/api\", sub);",
    ]);
    let got = rows(
        &[("src/sub.ts", &sub), ("src/main.ts", &main)],
        "h_mount_file",
    );
    assert_eq!(got, vec![rr("GET", "/api/x", None, "hono")]);
}

#[test]
fn hono_base_path_is_applied() {
    let s = src(&[
        "import { Hono } from \"hono\";",
        "const app = new Hono().basePath(\"/api\");",
        "app.get(\"/x\", (c) => c.text(\"\"));",
    ]);
    assert_eq!(
        rows_of(&s, "h_base"),
        vec![rr("GET", "/api/x", None, "hono")]
    );
}

#[test]
fn koa_router_prefix_is_applied() {
    let s = koa(&[
        "function h(ctx) {}",
        "const router = new Router({ prefix: \"/api\" });",
        "router.get(\"/x\", h);",
    ]);
    let got = rows_of(&s, "k_prefix");
    assert_eq!(got, vec![rr("GET", "/api/x", Some("h"), "koa-router")]);
}

#[test]
fn koa_router_accepts_the_koa_router_package_and_named_routes() {
    let s = src(&[
        "import Router from \"koa-router\";",
        "function h(ctx) {}",
        "const router = new Router();",
        "router.get(\"users\", \"/x\", h);",
        "router.post(\"/y/:id\", h);",
    ]);
    let got = rows_of(&s, "k_named");
    let want = vec![
        rr("GET", "/x", Some("h"), "koa-router"),
        rr("POST", "/y/{}", Some("h"), "koa-router"),
    ];
    assert_eq!(got, want);
}

#[test]
fn koa_app_use_of_routes_is_not_a_route() {
    let s = koa(&[
        "const router = new Router();",
        "const app = { use(x) {} };",
        "app.use(router.routes());",
    ]);
    assert_eq!(rows_of(&s, "k_use"), vec![]);
}

#[test]
fn koa_router_use_of_another_router_composes_the_mount() {
    let s = koa(&[
        "const other = new Router();",
        "other.get(\"/x\", (ctx) => {});",
        "const router = new Router();",
        "router.use(\"/sub\", other.routes());",
    ]);
    assert_eq!(
        rows_of(&s, "k_mount"),
        vec![rr("GET", "/sub/x", None, "koa-router")]
    );
}
