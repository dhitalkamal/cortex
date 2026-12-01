//! http_calls host: absolute http(s) urls carry their authority, relative ones have none; a host call never links as exact.
#[path = "common/http.rs"]
mod http;
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::{HttpCall, HttpLinks, HttpRoute};
use cortex_core::http::link;
use http::*;

const GO_HEAD: &str = "package main\n\nimport \"net/http\"\n\n";

type HostRow = (String, Option<String>);

fn hosts(files: &[(&str, &str)], tag: &str) -> Vec<HostRow> {
    let (got, root) = full(files, tag);
    let _ = std::fs::remove_dir_all(root);
    got.iter()
        .map(|c| (c.path_template.clone(), c.host.clone()))
        .collect()
}

fn h(t: &str, host: Option<&str>) -> HostRow {
    (t.to_string(), host.map(str::to_string))
}

#[test]
fn ts_absolute_urls_carry_their_host_and_relative_ones_none() {
    let src = "fetch(\"https://api.github.com/users\");\n\
fetch(\"http://localhost:8000/a\");\n\
fetch(\"https://user:pw@h.example.com/b\");\n\
fetch(\"/c\");\n";
    let want = vec![
        h("/users", Some("api.github.com")),
        h("/a", Some("localhost:8000")),
        h("/b", Some("h.example.com")),
        h("/c", None),
    ];
    assert_eq!(hosts(&[("src/a.ts", src)], "host_ts"), want);
}

#[test]
fn axios_absolute_base_url_gives_the_host() {
    let src = "import axios from \"axios\";\n\
const api = axios.create({ baseURL: \"https://api.x.com/v1\" });\n\
api.get(\"/users\");\n";
    let want = vec![h("/v1/users", Some("api.x.com"))];
    assert_eq!(hosts(&[("src/a.ts", src)], "host_axios"), want);
}

#[test]
fn axios_relative_base_url_gives_no_host() {
    let src = "import axios from \"axios\";\n\
const api = axios.create({ baseURL: \"/api\" });\n\
api.get(\"/users\");\n";
    assert_eq!(
        hosts(&[("src/a.ts", src)], "host_axios_rel"),
        vec![h("/api/users", None)]
    );
}

#[test]
fn ky_absolute_prefix_url_gives_the_host() {
    let src = "import ky from \"ky\";\n\
const api = ky.create({ prefixUrl: \"https://api.x.com/v2\" });\n\
api.get(\"items\");\n";
    let want = vec![h("/v2/items", Some("api.x.com"))];
    assert_eq!(hosts(&[("src/a.ts", src)], "host_ky"), want);
}

#[test]
fn python_absolute_urls_carry_their_host() {
    let src = "import requests\n\
requests.get(\"https://api.github.com/users\")\n\
requests.get(\"http://localhost:8000/a\")\n\
requests.get(\"/b\")\n";
    let want = vec![
        h("/users", Some("api.github.com")),
        h("/a", Some("localhost:8000")),
        h("/b", None),
    ];
    assert_eq!(hosts(&[("src/a.py", src)], "host_py"), want);
}

#[test]
fn python_absolute_base_constant_gives_the_host() {
    let src = "import requests\n\
BASE = \"https://api.x.com\"\n\
requests.get(BASE + \"/y\")\n";
    let want = vec![h("/y", Some("api.x.com"))];
    assert_eq!(hosts(&[("src/a.py", src)], "host_py_base"), want);
}

#[test]
fn python_relative_base_constant_gives_no_host() {
    let src = "import requests\nBASE = \"/api\"\nrequests.get(BASE + \"/y\")\n";
    assert_eq!(
        hosts(&[("src/a.py", src)], "host_py_rel"),
        vec![h("/api/y", None)]
    );
}

#[test]
fn go_absolute_urls_carry_their_host() {
    let body = "func f() {\n\
\thttp.Get(\"https://api.github.com/users\")\n\
\thttp.Get(\"http://localhost:8000/a\")\n\
\thttp.Get(\"/b\")\n\
}\n";
    let src = format!("{GO_HEAD}{body}");
    let want = vec![
        h("/users", Some("api.github.com")),
        h("/a", Some("localhost:8000")),
        h("/b", None),
    ];
    assert_eq!(hosts(&[("svc/a.go", src.as_str())], "host_go"), want);
}

fn mk_call(host: Option<&str>) -> HttpCall {
    HttpCall {
        method: "GET".to_string(),
        path_template: "/api/users".to_string(),
        raw: "/api/users".to_string(),
        path: "web/client.ts".to_string(),
        line: 1,
        column: 1,
        confidence: "exact",
        client: "fetch".to_string(),
        host: host.map(str::to_string),
    }
}

fn mk_route() -> HttpRoute {
    HttpRoute {
        method: "GET".to_string(),
        path_template: "/api/users".to_string(),
        handler: None,
        path: "api/server.ts".to_string(),
        line: 1,
        column: 1,
        framework: "express".to_string(),
    }
}

#[test]
fn a_call_with_a_host_links_as_possible_not_exact() {
    let (c, r) = (mk_call(Some("api.example.com")), mk_route());
    let want = HttpLinks {
        links: vec![links::lk(&c, &r, "possible")],
        ..links::none()
    };
    assert_eq!(link(&[c], &[r]), want);
}

#[test]
fn a_call_without_a_host_still_links_as_exact() {
    let (c, r) = (mk_call(None), mk_route());
    let want = HttpLinks {
        links: vec![links::lk(&c, &r, "exact")],
        ..links::none()
    };
    assert_eq!(link(&[c], &[r]), want);
}
