//! http_routes on next.js: app router route files and pages router api files.
#[path = "common/http_routes.rs"]
mod routes;

use cortex_agent::{HttpRoute, RouteHandler};
use routes::*;

fn one(rel: &str, source: &str, tag: &str) -> Vec<Row> {
    rows(&[(rel, source)], tag)
}

const GET_FN: &str = "export function GET(req) {}\n";
const PAGES_FN: &str = "export default function handler(req, res) {}\n";

#[test]
fn app_route_exports_are_routes_with_their_handlers() {
    let s = src(&[
        "export function GET(req) {}",
        "export async function POST(req) {}",
        "export const DELETE = async (req) => {};",
    ]);
    let got = one("app/api/users/route.ts", &s, "n_app");
    let want = vec![
        rr("GET", "/api/users", Some("GET"), "next-app"),
        rr("POST", "/api/users", Some("POST"), "next-app"),
        rr("DELETE", "/api/users", Some("DELETE"), "next-app"),
    ];
    assert_eq!(got, want);
}

#[test]
fn an_export_clause_counts() {
    let s = src(&["function GET(req) {}", "export { GET };"]);
    let got = one("app/api/x/route.ts", &s, "n_clause");
    assert_eq!(got, vec![rr("GET", "/api/x", Some("GET"), "next-app")]);
}

#[test]
fn dynamic_catch_all_and_optional_segments_become_placeholders() {
    let cases = [
        ("app/api/users/[id]/route.ts", "/api/users/{}"),
        ("app/api/docs/[...slug]/route.ts", "/api/docs/{}"),
        ("app/api/shop/[[...slug]]/route.ts", "/api/shop/{}"),
    ];
    for (i, (rel, want)) in cases.iter().enumerate() {
        let got = one(rel, GET_FN, &format!("n_dyn{i}"));
        assert_eq!(got, vec![rr("GET", want, Some("GET"), "next-app")], "{rel}");
    }
}

#[test]
fn route_groups_are_removed_and_src_app_is_recognized() {
    let a = one("app/(group)/api/ping/route.ts", GET_FN, "n_group");
    let b = one("src/app/api/ping/route.ts", GET_FN, "n_srcapp");
    let want = vec![rr("GET", "/api/ping", Some("GET"), "next-app")];
    assert_eq!(a, want);
    assert_eq!(b, want);
}

#[test]
fn only_http_method_exports_count() {
    let s = src(&[
        "export function helper() {}",
        "export function get() {}",
        "export const dynamic = \"force-static\";",
        "export function PATCH() {}",
    ]);
    let got = one("app/api/y/route.ts", &s, "n_only");
    assert_eq!(got, vec![rr("PATCH", "/api/y", Some("PATCH"), "next-app")]);
}

#[test]
fn files_that_are_not_app_route_files_are_not_routes() {
    assert_eq!(one("lib/api/route.ts", GET_FN, "n_lib"), vec![]);
    assert_eq!(one("app/page.tsx", GET_FN, "n_page"), vec![]);
    assert_eq!(one("app/api/users/handler.ts", GET_FN, "n_other"), vec![]);
}

#[test]
fn the_position_is_the_export_name() {
    // "export function " is 16 bytes, so GET starts at column 17.
    let s = src(&["// a", "export function GET(req) {}"]);
    let (got, root) = full(&[("app/api/p/route.ts", &s)], "n_pos");
    let path = root
        .join("app/api/p/route.ts")
        .to_str()
        .unwrap()
        .to_string();
    let _ = std::fs::remove_dir_all(&root);
    let want = HttpRoute {
        method: "GET".to_string(),
        path_template: "/api/p".to_string(),
        handler: Some(RouteHandler {
            name: "GET".to_string(),
            path: path.clone(),
            line: 2,
            column: 17,
        }),
        path,
        line: 2,
        column: 17,
        framework: "next-app".to_string(),
    };
    assert_eq!(got, vec![want]);
}

#[test]
fn pages_api_default_export_is_an_any_route() {
    let got = one("pages/api/users.ts", PAGES_FN, "n_pages");
    assert_eq!(
        got,
        vec![rr("ANY", "/api/users", Some("handler"), "next-pages")]
    );
}

#[test]
fn pages_api_index_dynamic_and_src_variants_are_normalized() {
    let cases = [
        ("pages/api/users/index.ts", "/api/users"),
        ("pages/api/users/[id].ts", "/api/users/{}"),
        ("src/pages/api/ping.js", "/api/ping"),
        ("pages/api/index.ts", "/api"),
    ];
    for (i, (rel, want)) in cases.iter().enumerate() {
        let got = one(rel, PAGES_FN, &format!("n_pg{i}"));
        assert_eq!(
            got,
            vec![rr("ANY", want, Some("handler"), "next-pages")],
            "{rel}"
        );
    }
}

#[test]
fn anonymous_default_exports_have_no_handler() {
    let a = one(
        "pages/api/a.ts",
        "export default function (req, res) {}\n",
        "n_anon1",
    );
    let b = one(
        "pages/api/b.ts",
        "export default (req, res) => {};\n",
        "n_anon2",
    );
    assert_eq!(a, vec![rr("ANY", "/api/a", None, "next-pages")]);
    assert_eq!(b, vec![rr("ANY", "/api/b", None, "next-pages")]);
}

#[test]
fn pages_outside_api_are_not_routes() {
    assert_eq!(one("pages/users.tsx", PAGES_FN, "n_nonapi"), vec![]);
}
