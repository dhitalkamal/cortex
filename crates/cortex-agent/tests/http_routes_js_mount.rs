//! http_routes on express: router mounting within a file, across files, nested, repeated.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

const HEAD: [&str; 3] = [
    "import express from \"express\";",
    "const app = express();",
    "const router = express.Router();",
];

fn mounted(body: &[&str]) -> String {
    let mut lines: Vec<&str> = HEAD.to_vec();
    lines.extend_from_slice(body);
    src(&lines)
}

fn templates(files: &[(&str, &str)], tag: &str) -> Vec<String> {
    rows(files, tag).into_iter().map(|r| r.1).collect()
}

#[test]
fn a_router_mounted_in_the_same_file_gets_the_prefix() {
    let s = mounted(&[
        "function h(req, res) {}",
        "router.get(\"/users\", h);",
        "app.use(\"/api\", router);",
    ]);
    let got = rows_of(&s, "m_same");
    assert_eq!(got, vec![rr("GET", "/api/users", Some("h"), "express")]);
}

#[test]
fn a_default_exported_router_from_another_file_is_prefixed() {
    let users = mounted(&[
        "router.get(\"/users\", (q, s) => {});",
        "export default router;",
    ]);
    let main = src(&[
        "import express from \"express\";",
        "import router from \"./users\";",
        "const app = express();",
        "app.use(\"/api/v1\", router);",
    ]);
    let files = [
        ("src/users.ts", users.as_str()),
        ("src/main.ts", main.as_str()),
    ];
    assert_eq!(templates(&files, "m_default"), ["/api/v1/users"]);
}

#[test]
fn a_commonjs_exported_router_from_another_file_is_prefixed() {
    let users = src(&[
        "const express = require(\"express\");",
        "const router = express.Router();",
        "router.get(\"/users\", (q, s) => {});",
        "module.exports = router;",
    ]);
    let main = src(&[
        "const express = require(\"express\");",
        "const router = require(\"./users\");",
        "const app = express();",
        "app.use(\"/api\", router);",
    ]);
    let files = [
        ("src/users.js", users.as_str()),
        ("src/main.js", main.as_str()),
    ];
    assert_eq!(templates(&files, "m_cjs"), ["/api/users"]);
}

#[test]
fn a_named_exported_router_from_another_file_is_prefixed() {
    let users = src(&[
        "import express from \"express\";",
        "export const router = express.Router();",
        "router.get(\"/users\", (q, s) => {});",
    ]);
    let main = src(&[
        "import express from \"express\";",
        "import { router } from \"./users\";",
        "const app = express();",
        "app.use(\"/api\", router);",
    ]);
    let files = [
        ("src/users.ts", users.as_str()),
        ("src/main.ts", main.as_str()),
    ];
    assert_eq!(templates(&files, "m_named"), ["/api/users"]);
}

#[test]
fn nested_mounts_compose_prefixes() {
    let s = mounted(&[
        "const inner = express.Router();",
        "inner.get(\"/leaf\", (q, s) => {});",
        "router.use(\"/mid\", inner);",
        "app.use(\"/api\", router);",
    ]);
    assert_eq!(
        templates(&[("src/a.ts", &s)], "m_nested"),
        ["/api/mid/leaf"]
    );
}

#[test]
fn a_mount_without_a_resolvable_path_keeps_the_router_paths() {
    let s = mounted(&[
        "declare const prefix: string;",
        "router.get(\"/users\", (q, s) => {});",
        "app.use(prefix, router);",
    ]);
    assert_eq!(templates(&[("src/a.ts", &s)], "m_unknown"), ["/users"]);
}

#[test]
fn an_unmounted_router_keeps_its_own_paths() {
    let s = mounted(&["router.get(\"/users\", (q, s) => {});"]);
    assert_eq!(templates(&[("src/a.ts", &s)], "m_never"), ["/users"]);
}

#[test]
fn a_router_mounted_twice_yields_both_prefixed_variants() {
    let s = mounted(&[
        "router.get(\"/users\", (q, s) => {});",
        "app.use(\"/v1\", router);",
        "app.use(\"/v2\", router);",
    ]);
    let mut got = templates(&[("src/a.ts", &s)], "m_twice");
    got.sort();
    assert_eq!(got, ["/v1/users", "/v2/users"]);
}

#[test]
fn a_mounted_router_root_route_has_no_trailing_slash() {
    let s = mounted(&[
        "router.get(\"/\", (q, s) => {});",
        "app.use(\"/api/\", router);",
    ]);
    assert_eq!(templates(&[("src/a.ts", &s)], "m_root"), ["/api"]);
}
