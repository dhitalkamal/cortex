//! http_routes on express and hono: named and mid-path wildcards become placeholders.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

#[test]
fn express_named_wildcard_becomes_a_placeholder() {
    let s = src(&[
        "import express from \"express\";",
        "const app = express();",
        "function h(req, res) {}",
        "app.get(\"/files/*path\", h);",
    ]);
    let got = rows_of(&s, "w_express");
    assert_eq!(got, vec![rr("GET", "/files/{}", Some("h"), "express")]);
}

#[test]
fn hono_wildcard_becomes_a_placeholder() {
    let s = src(&[
        "import { Hono } from \"hono\";",
        "const app = new Hono();",
        "function h(c) {}",
        "app.get(\"/files/*\", h);",
    ]);
    let got = rows_of(&s, "w_hono");
    assert_eq!(got, vec![rr("GET", "/files/{}", Some("h"), "hono")]);
}

#[test]
fn a_named_wildcard_mid_path_keeps_the_rest_of_the_path() {
    let s = src(&[
        "import express from \"express\";",
        "const app = express();",
        "function h(req, res) {}",
        "app.get(\"/a/*name/b\", h);",
    ]);
    let got = rows_of(&s, "w_mid");
    assert_eq!(got, vec![rr("GET", "/a/{}/b", Some("h"), "express")]);
}
