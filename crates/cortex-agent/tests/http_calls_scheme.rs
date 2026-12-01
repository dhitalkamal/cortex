//! http_calls schemes: only http, https and relative urls are http calls; other schemes are dropped.
#[path = "common/http.rs"]
mod http;
#[path = "common/http_links.rs"]
mod links;

use http::*;

const GO_HEAD: &str = "package main\n\nimport \"net/http\"\n\n";

fn go(body: &str, tag: &str) -> Vec<Row> {
    let src = format!("{GO_HEAD}{body}");
    rows(&[("svc/a.go", src.as_str())], tag)
}

#[test]
fn ts_calls_with_a_non_http_scheme_are_not_calls() {
    let src = "import axios from \"axios\";\n\
fetch(\"invalid://example.org/x\");\n\
fetch(\"ftp://h/x\");\n\
fetch(\"ws://h/x\");\n\
fetch(\"file:///x\");\n\
axios.get(\"ftp://h/y\");\n";
    assert_eq!(rows_of(src, "scheme_ts_drop"), vec![]);
}

#[test]
fn ts_http_https_and_relative_urls_still_give_calls() {
    let src = "import axios from \"axios\";\n\
fetch(\"http://h/a\");\n\
fetch(\"https://h/b\");\n\
fetch(\"/c\");\n\
axios.get(\"https://h/d\");\n";
    let want = vec![
        r("GET", "/a", "exact", "fetch"),
        r("GET", "/b", "exact", "fetch"),
        r("GET", "/c", "exact", "fetch"),
        r("GET", "/d", "exact", "axios"),
    ];
    assert_eq!(rows_of(src, "scheme_ts_keep"), want);
}

#[test]
fn python_calls_with_a_non_http_scheme_are_not_calls() {
    let src = "import requests\n\
requests.get(\"invalid://example.org/x\")\n\
requests.get(\"ftp://h/x\")\n\
requests.post(\"ws://h/x\")\n\
requests.get(\"file:///x\")\n";
    assert_eq!(rows(&[("src/a.py", src)], "scheme_py_drop"), vec![]);
}

#[test]
fn python_http_https_and_relative_urls_still_give_calls() {
    let src = "import requests\n\
requests.get(\"http://h/a\")\n\
requests.get(\"https://h/b\")\n\
requests.get(\"/c\")\n";
    let want = vec![
        r("GET", "/a", "exact", "requests"),
        r("GET", "/b", "exact", "requests"),
        r("GET", "/c", "exact", "requests"),
    ];
    assert_eq!(rows(&[("src/a.py", src)], "scheme_py_keep"), want);
}

#[test]
fn go_calls_with_a_non_http_scheme_are_not_calls() {
    let body = "func f() {\n\
\thttp.Get(\"invalid://example.org/x\")\n\
\thttp.Get(\"ftp://h/x\")\n\
\thttp.Get(\"ws://h/x\")\n\
\thttp.Get(\"file:///x\")\n\
}\n";
    assert_eq!(go(body, "scheme_go_drop"), vec![]);
}

#[test]
fn go_http_https_and_relative_urls_still_give_calls() {
    let body = "func f() {\n\
\thttp.Get(\"http://h/a\")\n\
\thttp.Get(\"https://h/b\")\n\
\thttp.Get(\"/c\")\n\
}\n";
    let want = vec![
        r("GET", "/a", "exact", "net/http"),
        r("GET", "/b", "exact", "net/http"),
        r("GET", "/c", "exact", "net/http"),
    ];
    assert_eq!(go(body, "scheme_go_keep"), want);
}

#[test]
fn a_relative_path_with_a_url_in_its_query_is_still_a_call() {
    let (got, root) = full(
        &[("src/a.ts", "fetch(\"/redirect?to=https://x.com\");\n")],
        "scheme_query",
    );
    let _ = std::fs::remove_dir_all(root);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path_only(), "/redirect");
}

#[test]
fn a_call_to_an_absolute_url_never_links_as_exact() {
    let client = "fetch(\"https://api.example.com/api/users\");\n";
    let server = links::express(&[
        "function list(req, res) {}",
        "app.get(\"/api/users\", list);",
    ]);
    let files = [
        ("web/client.ts", client),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = links::load(&files, "scheme_possible");
    let got = agent.http_links(&dir.root);
    let confidences: Vec<&str> = got.links.iter().map(|k| k.confidence).collect();
    assert_eq!(confidences, vec!["possible"]);
    assert_eq!(got.unmatched_calls, vec![]);
}

#[test]
fn a_relative_call_to_the_same_route_is_still_exact() {
    let client = "fetch(\"/api/users\");\n";
    let server = links::express(&[
        "function list(req, res) {}",
        "app.get(\"/api/users\", list);",
    ]);
    let files = [
        ("web/client.ts", client),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = links::load(&files, "scheme_exact");
    let got = agent.http_links(&dir.root);
    let confidences: Vec<&str> = got.links.iter().map(|k| k.confidence).collect();
    assert_eq!(confidences, vec!["exact"]);
}
