//! http_routes on go net/http: patterns, handlers, receiver checks, robustness.
#[path = "common/http_routes.rs"]
mod routes;

use cortex_agent::{HttpRoute, RouteHandler};
use routes::*;

const LIST: &str = "func list(w http.ResponseWriter, r *http.Request) {}";

/// a `package main` file importing net/http, with `decls` at top level and `stmts` in main.
fn go_src(decls: &[&str], stmts: &[&str]) -> String {
    let mut lines: Vec<String> = ["package main", "", "import \"net/http\"", ""]
        .iter()
        .map(|s| s.to_string())
        .collect();
    lines.extend(decls.iter().map(|s| s.to_string()));
    lines.push("func main() {".to_string());
    lines.extend(stmts.iter().map(|s| format!("\t{s}")));
    lines.push("}".to_string());
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    src(&refs)
}

fn go_rows(source: &str, tag: &str) -> Vec<Row> {
    rows(&[("src/a.go", source)], tag)
}

#[test]
fn http_handlefunc_resolves_its_named_handler() {
    let s = go_src(&[LIST], &["http.HandleFunc(\"/users\", list)"]);
    let got = go_rows(&s, "g_hf");
    assert_eq!(got, vec![rr("ANY", "/users", Some("list"), "net/http")]);
}

#[test]
fn handle_with_a_handlerfunc_conversion_resolves_the_wrapped_function() {
    let s = go_src(&[LIST], &["http.Handle(\"/x\", http.HandlerFunc(list))"]);
    let got = go_rows(&s, "g_hconv");
    assert_eq!(got, vec![rr("ANY", "/x", Some("list"), "net/http")]);
}

#[test]
fn a_servemux_variable_registers_routes() {
    let s = go_src(
        &[LIST],
        &[
            "mux := http.NewServeMux()",
            "mux.HandleFunc(\"/users\", list)",
            "mux.Handle(\"/y\", http.HandlerFunc(list))",
        ],
    );
    let got = go_rows(&s, "g_mux");
    let want = vec![
        rr("ANY", "/users", Some("list"), "net/http"),
        rr("ANY", "/y", Some("list"), "net/http"),
    ];
    assert_eq!(got, want);
}

#[test]
fn go_122_patterns_split_method_and_normalize_params() {
    let s = go_src(
        &[LIST],
        &[
            "mux := http.NewServeMux()",
            "mux.HandleFunc(\"GET /users/{id}\", list)",
            "mux.HandleFunc(\"POST /users\", list)",
            "mux.HandleFunc(\"/rest/{id...}\", list)",
            "mux.HandleFunc(\"GET /files/{path...}\", list)",
            "mux.HandleFunc(\"GET /{$}\", list)",
        ],
    );
    let got: Vec<(String, String)> = go_rows(&s, "g_122")
        .into_iter()
        .map(|r| (r.0, r.1))
        .collect();
    let want = [
        ("GET", "/users/{}"),
        ("POST", "/users"),
        ("ANY", "/rest/{}"),
        ("GET", "/files/{}"),
        ("GET", "/"),
    ];
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(m, p)| (m.to_string(), p.to_string()))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn host_prefixed_patterns_are_not_tracked() {
    let s = go_src(
        &[LIST],
        &[
            "mux := http.NewServeMux()",
            "mux.HandleFunc(\"example.com/x\", list)",
            "mux.HandleFunc(\"/kept\", list)",
        ],
    );
    let got = go_rows(&s, "g_host");
    assert_eq!(got, vec![rr("ANY", "/kept", Some("list"), "net/http")]);
}

#[test]
fn a_method_value_handler_resolves_to_the_method_definition() {
    let s = go_src(
        &[
            "type server struct{}",
            "",
            "func (s *server) list(w http.ResponseWriter, r *http.Request) {}",
            "",
        ],
        &[
            "s := &server{}",
            "mux := http.NewServeMux()",
            "mux.HandleFunc(\"/users\", s.list)",
        ],
    );
    let got = go_rows(&s, "g_method");
    assert_eq!(got, vec![rr("ANY", "/users", Some("list"), "net/http")]);
}

#[test]
fn inline_func_literals_and_stripprefix_have_no_handler() {
    let s = go_src(
        &[],
        &[
            "http.HandleFunc(\"/inline\", func(w http.ResponseWriter, r *http.Request) {})",
            "http.Handle(\"/static/\", http.StripPrefix(\"/static/\", http.FileServer(http.Dir(\".\"))))",
        ],
    );
    let got = go_rows(&s, "g_none");
    let want = vec![
        rr("ANY", "/inline", None, "net/http"),
        rr("ANY", "/static", None, "net/http"),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_non_literal_pattern_is_skipped() {
    let s = go_src(
        &[LIST],
        &[
            "p := \"/dyn\"",
            "http.HandleFunc(p, list)",
            "http.HandleFunc(\"/ok\", list)",
        ],
    );
    let got = go_rows(&s, "g_dyn");
    assert_eq!(got, vec![rr("ANY", "/ok", Some("list"), "net/http")]);
}

#[test]
fn a_receiver_that_is_not_a_servemux_is_not_a_route() {
    let s = go_src(
        &[
            LIST,
            "",
            "type store struct{}",
            "",
            "func (c *store) HandleFunc(k string, f func(http.ResponseWriter, *http.Request)) {}",
            "",
        ],
        &["cache := &store{}", "cache.HandleFunc(\"/x\", list)"],
    );
    assert_eq!(go_rows(&s, "g_cache"), Vec::<Row>::new());
}

#[test]
fn positions_point_at_the_receiver_and_the_handler_definition() {
    let s = go_src(
        &[LIST, ""],
        &[
            "mux := http.NewServeMux()",
            "mux.HandleFunc(\"/users\", list)",
        ],
    );
    let (got, root) = full(&[("src/a.go", &s)], "g_pos");
    let path = root.join("src/a.go").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(&root);
    // line 5: `func list`, name at column 6; line 9: tab, then `mux` at column 2.
    let want = vec![HttpRoute {
        method: "ANY".to_string(),
        path_template: "/users".to_string(),
        handler: Some(RouteHandler {
            name: "list".to_string(),
            path: path.clone(),
            line: 5,
            column: 6,
        }),
        path,
        line: 9,
        column: 2,
        framework: "net/http".to_string(),
    }];
    assert_eq!(got, want);
}

#[test]
fn files_without_a_router_import_give_nothing() {
    let s = src(&[
        "package main",
        "",
        "func main() {",
        "\tmux := newMux()",
        "\tmux.HandleFunc(\"/x\", list)",
        "}",
    ]);
    assert_eq!(go_rows(&s, "g_noimp"), Vec::<Row>::new());
}

#[test]
fn two_loads_give_the_same_ordered_routes() {
    let s = go_src(
        &[LIST],
        &[
            "http.HandleFunc(\"/b\", list)",
            "http.HandleFunc(\"/a\", list)",
        ],
    );
    let files = [("src/z.go", s.as_str()), ("src/a.go", s.as_str())];
    let strip = |v: Vec<HttpRoute>| -> Vec<(String, usize, usize)> {
        v.into_iter().map(|r| (r.path, r.line, r.column)).collect()
    };
    let one = strip(full(&files, "g_det").0);
    let two = strip(full(&files, "g_det").0);
    assert_eq!(one, two);
    assert_eq!(one.len(), 4);
    let mut sorted = one.clone();
    sorted.sort();
    assert_eq!(one, sorted);
}

#[test]
fn a_syntax_error_in_one_file_does_not_hide_other_files() {
    let good = go_src(&[LIST], &["http.HandleFunc(\"/ok\", list)"]);
    let files = [
        (
            "src/a.go",
            "package main\nfunc ((( {\nhttp.HandleFunc(\"/x\", \n",
        ),
        ("src/b.go", good.as_str()),
    ];
    let got: Vec<String> = rows(&files, "g_syntax").into_iter().map(|r| r.1).collect();
    assert!(got.contains(&"/ok".to_string()), "got {got:?}");
}

#[test]
fn non_go_files_and_files_outside_root_are_ignored() {
    let s = go_src(&[LIST], &["http.HandleFunc(\"/x\", list)"]);
    let files = [
        ("src/a/x.go", s.as_str()),
        ("src/b/y.go", s.as_str()),
        ("notes.txt", s.as_str()),
        ("README.md", s.as_str()),
    ];
    let (agent, root) = load(&files, "g_root");
    let sub = root.join("src/a");
    let got = agent.http_routes(sub.to_str().unwrap());
    let all = agent.http_routes(root.to_str().unwrap());
    let _ = std::fs::remove_dir_all(&root);
    let paths: Vec<String> = got.iter().map(|r| r.path.clone()).collect();
    assert_eq!(paths, vec![sub.join("x.go").to_str().unwrap().to_string()]);
    assert_eq!(all.len(), 2);
}
