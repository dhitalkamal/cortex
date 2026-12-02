//! http_calls on go: net/http calls, method constants, concat and Sprintf urls, constants, clients.
#[path = "common/http.rs"]
mod http;

use http::*;

const HEAD: &str = "package main\n\nimport \"net/http\"\n\n";

fn go(body: &str, tag: &str) -> Vec<Row> {
    let src = format!("{HEAD}{body}");
    rows(&[("svc/a.go", src.as_str())], tag)
}

#[test]
fn package_functions_give_their_method() {
    let body = "func f() {\n\
\thttp.Get(\"/a\")\n\
\thttp.Get(\"http://h/b\")\n\
\thttp.Post(\"/c\", \"application/json\", nil)\n\
\thttp.Head(\"/d\")\n\
\thttp.PostForm(\"/e\", nil)\n\
}\n";
    let want = vec![
        r("GET", "/a", "exact", "net/http"),
        r("GET", "/b", "exact", "net/http"),
        r("POST", "/c", "exact", "net/http"),
        r("HEAD", "/d", "exact", "net/http"),
        r("POST", "/e", "exact", "net/http"),
    ];
    assert_eq!(go(body, "go_funcs"), want);
}

#[test]
fn new_request_reads_the_method_from_a_literal_or_a_constant() {
    let body = "func f() {\n\
\thttp.NewRequest(\"PUT\", \"/a\", nil)\n\
\thttp.NewRequest(http.MethodDelete, \"/b\", nil)\n\
}\n";
    let want = vec![
        r("PUT", "/a", "exact", "net/http"),
        r("DELETE", "/b", "exact", "net/http"),
    ];
    assert_eq!(go(body, "go_newreq"), want);
}

#[test]
fn new_request_with_context_reads_the_url_from_the_third_argument() {
    let body = "func f(ctx context.Context) {\n\
\thttp.NewRequestWithContext(ctx, \"GET\", \"/a\", nil)\n\
}\n";
    assert_eq!(
        go(body, "go_ctx"),
        vec![r("GET", "/a", "exact", "net/http")]
    );
}

#[test]
fn an_unknown_method_variable_is_skipped() {
    let body = "func f(m string) {\n\thttp.NewRequest(m, \"/a\", nil)\n}\n";
    assert_eq!(go(body, "go_method_unknown"), vec![]);
}

#[test]
fn raw_strings_concatenation_and_sprintf_are_read() {
    let body = "func f(id string, n int) {\n\
\thttp.Get(`/raw`)\n\
\thttp.Get(\"/users/\" + id)\n\
\thttp.Get(fmt.Sprintf(\"/users/%d\", n))\n\
\thttp.Get(fmt.Sprintf(\"/a/%s/b/%v\", id, n))\n\
}\n";
    let want = vec![
        r("GET", "/raw", "exact", "net/http"),
        r("GET", "/users/{}", "possible", "net/http"),
        r("GET", "/users/{}", "possible", "net/http"),
        r("GET", "/a/{}/b/{}", "possible", "net/http"),
    ];
    assert_eq!(go(body, "go_forms"), want);
}

#[test]
fn constants_resolve_in_the_same_file_and_the_same_package() {
    let a = format!(
        "{HEAD}const base = \"/api\"\n\nfunc f() {{\n\thttp.Get(base + \"/x\")\n\thttp.Get(shared + \"/y\")\n}}\n"
    );
    let files = [
        ("svc/a.go", a.as_str()),
        ("svc/b.go", "package main\n\nconst shared = \"/v2\"\n"),
    ];
    let want = vec![
        r("GET", "/api/x", "exact", "net/http"),
        r("GET", "/v2/y", "exact", "net/http"),
    ];
    assert_eq!(rows(&files, "go_const"), want);
}

#[test]
fn a_fully_unknown_url_is_skipped() {
    let body = "func f(u string) {\n\thttp.Get(u)\n}\n";
    assert_eq!(go(body, "go_unknown"), vec![]);
}

#[test]
fn methods_on_an_http_client_are_found_but_other_receivers_are_not() {
    let body = "func f(cache Cache) {\n\
\tclient := &http.Client{}\n\
\tclient.Get(\"/a\")\n\
\tvar c2 http.Client\n\
\tc2.Post(\"/b\", \"text/plain\", nil)\n\
\tcache.Get(\"/c\")\n\
}\n";
    let want = vec![
        r("GET", "/a", "exact", "net/http"),
        r("POST", "/b", "exact", "net/http"),
    ];
    assert_eq!(go(body, "go_client"), want);
}

#[test]
fn results_are_ordered_by_path_line_column_and_stable_across_loads() {
    let b = format!("{HEAD}func g() {{ http.Get(\"/b2\"); http.Get(\"/b1\") }}\n");
    let a = format!("{HEAD}\nfunc f() {{\n\thttp.Get(\"/a\")\n}}\n");
    let files = [("svc/b.go", b.as_str()), ("svc/a.go", a.as_str())];
    let (first, root) = full(&files, "go_order");
    let (second, root2) = full(&files, "go_order2");
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(root2);
    let tpl: Vec<_> = first.iter().map(|c| c.path_template.as_str()).collect();
    assert_eq!(tpl, vec!["/a", "/b2", "/b1"]);
    let pos: Vec<_> = first.iter().map(|c| (c.line, c.column)).collect();
    assert_eq!(pos, vec![(7, 2), (5, 12), (5, 29)]);
    let pos2: Vec<_> = second.iter().map(|c| (c.line, c.column)).collect();
    assert_eq!(pos, pos2);
}

#[test]
fn line_column_path_raw_and_client_are_reported_for_the_call_start() {
    let body = "func f(id string) {\n\
\t_, _ = http.Get(\"/users/\" + id)\n\
}\n";
    let src = format!("{HEAD}{body}");
    let (got, root) = full(&[("svc/a.go", src.as_str())], "go_pos");
    let path = root.join("svc/a.go").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(root);
    let want = cortex_agent::HttpCall {
        method: "GET".to_string(),
        path_template: "/users/{}".to_string(),
        host: None,
        raw: "\"/users/\" + id".to_string(),
        path,
        line: 6,
        column: 9,
        confidence: "possible",
        client: "net/http".to_string(),
    };
    assert_eq!(got, vec![want]);
}
