//! http_routes on go gin and chi: methods, params, groups, mounts, receiver checks.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

const GIN_LIST: &str = "func list(c *gin.Context) {}";
const CHI_LIST: &str = "func list(w http.ResponseWriter, r *http.Request) {}";

fn go_src(imports: &[&str], decls: &[&str], stmts: &[&str]) -> String {
    let mut lines: Vec<String> = vec!["package main".into(), "".into(), "import (".into()];
    lines.extend(imports.iter().map(|i| format!("\t\"{i}\"")));
    lines.push(")".into());
    lines.push("".into());
    lines.extend(decls.iter().map(|s| s.to_string()));
    lines.push("func main() {".into());
    lines.extend(stmts.iter().map(|s| format!("\t{s}")));
    lines.push("}".into());
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    src(&refs)
}

fn gin_rows(decls: &[&str], stmts: &[&str], tag: &str) -> Vec<Row> {
    let s = go_src(&["github.com/gin-gonic/gin"], decls, stmts);
    rows(&[("src/a.go", &s)], tag)
}

fn chi_rows(decls: &[&str], stmts: &[&str], tag: &str) -> Vec<Row> {
    let s = go_src(&["net/http", "github.com/go-chi/chi/v5"], decls, stmts);
    rows(&[("src/a.go", &s)], tag)
}

#[test]
fn gin_methods_are_upper_cased_and_inline_handlers_are_none() {
    let got = gin_rows(
        &[],
        &[
            "r := gin.Default()",
            "r.GET(\"/a\", func(c *gin.Context) {})",
            "r.POST(\"/b\", func(c *gin.Context) {})",
            "r.PUT(\"/c\", func(c *gin.Context) {})",
            "r.PATCH(\"/d\", func(c *gin.Context) {})",
            "r.DELETE(\"/e\", func(c *gin.Context) {})",
            "r.HEAD(\"/f\", func(c *gin.Context) {})",
            "r.OPTIONS(\"/g\", func(c *gin.Context) {})",
        ],
        "gin_methods",
    );
    let want = vec![
        rr("GET", "/a", None, "gin"),
        rr("POST", "/b", None, "gin"),
        rr("PUT", "/c", None, "gin"),
        rr("PATCH", "/d", None, "gin"),
        rr("DELETE", "/e", None, "gin"),
        rr("HEAD", "/f", None, "gin"),
        rr("OPTIONS", "/g", None, "gin"),
    ];
    assert_eq!(got, want);
}

#[test]
fn gin_any_handle_and_new_engines() {
    let got = gin_rows(
        &[GIN_LIST],
        &[
            "r := gin.New()",
            "r.Any(\"/x\", list)",
            "r.Handle(\"GET\", \"/y\", list)",
        ],
        "gin_any",
    );
    let want = vec![
        rr("ANY", "/x", Some("list"), "gin"),
        rr("GET", "/y", Some("list"), "gin"),
    ];
    assert_eq!(got, want);
}

#[test]
fn gin_params_and_wildcards_become_placeholders() {
    let got = gin_rows(
        &[GIN_LIST],
        &[
            "r := gin.Default()",
            "r.GET(\"/users/:id\", list)",
            "r.GET(\"/files/*path\", list)",
        ],
        "gin_params",
    );
    let paths: Vec<String> = got.into_iter().map(|r| r.1).collect();
    assert_eq!(paths, ["/users/{}", "/files/{}"]);
}

#[test]
fn gin_handler_is_the_last_argument() {
    let got = gin_rows(
        &["func auth(c *gin.Context) {}", GIN_LIST],
        &["r := gin.Default()", "r.GET(\"/a\", auth, list)"],
        "gin_last",
    );
    assert_eq!(got, vec![rr("GET", "/a", Some("list"), "gin")]);
}

#[test]
fn gin_groups_prefix_their_routes_and_nest() {
    let got = gin_rows(
        &[GIN_LIST],
        &[
            "r := gin.Default()",
            "v1 := r.Group(\"/api/v1\")",
            "v1.GET(\"/users\", list)",
            "adm := v1.Group(\"/admin\")",
            "adm.POST(\"/x/:id\", list)",
        ],
        "gin_groups",
    );
    let want = vec![
        rr("GET", "/api/v1/users", Some("list"), "gin"),
        rr("POST", "/api/v1/admin/x/{}", Some("list"), "gin"),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_gin_group_passed_to_a_function_is_skipped_without_crashing() {
    let got = gin_rows(
        &[
            GIN_LIST,
            "",
            "func register(g *gin.RouterGroup) {",
            "\tg.GET(\"/inner\", list)",
            "}",
            "",
        ],
        &[
            "r := gin.Default()",
            "v1 := r.Group(\"/api\")",
            "register(v1)",
            "r.GET(\"/top\", list)",
        ],
        "gin_fn",
    );
    assert_eq!(got, vec![rr("GET", "/top", Some("list"), "gin")]);
}

#[test]
fn a_method_call_on_a_non_gin_receiver_is_not_a_route() {
    let got = gin_rows(
        &[
            GIN_LIST,
            "",
            "type store struct{}",
            "",
            "func (s *store) GET(k string, f func(*gin.Context)) {}",
            "",
        ],
        &["cache := &store{}", "cache.GET(\"/x\", list)"],
        "gin_cache",
    );
    assert_eq!(got, Vec::<Row>::new());
}

#[test]
fn chi_methods_are_upper_cased() {
    let got = chi_rows(
        &[CHI_LIST],
        &[
            "r := chi.NewRouter()",
            "r.Get(\"/a\", list)",
            "r.Post(\"/b\", list)",
            "r.Put(\"/c\", list)",
            "r.Patch(\"/d\", list)",
            "r.Delete(\"/e\", list)",
            "r.Head(\"/f\", list)",
            "r.Options(\"/g\", list)",
        ],
        "chi_methods",
    );
    let verbs = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
    let paths = ["/a", "/b", "/c", "/d", "/e", "/f", "/g"];
    let want: Vec<Row> = verbs
        .iter()
        .zip(paths)
        .map(|(m, p)| rr(m, p, Some("list"), "chi"))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn chi_method_handlefunc_and_handle() {
    let got = chi_rows(
        &[CHI_LIST],
        &[
            "r := chi.NewRouter()",
            "r.Method(\"GET\", \"/x\", http.HandlerFunc(list))",
            "r.HandleFunc(\"/y\", list)",
            "r.Handle(\"/z\", http.HandlerFunc(list))",
        ],
        "chi_any",
    );
    let want = vec![
        rr("GET", "/x", Some("list"), "chi"),
        rr("ANY", "/y", Some("list"), "chi"),
        rr("ANY", "/z", Some("list"), "chi"),
    ];
    assert_eq!(got, want);
}

#[test]
fn chi_params_regex_params_and_wildcards_become_placeholders() {
    let got = chi_rows(
        &[CHI_LIST],
        &[
            "r := chi.NewRouter()",
            "r.Get(\"/users/{id}\", list)",
            "r.Get(\"/n/{id:[0-9]+}\", list)",
            "r.Get(\"/files/*\", list)",
        ],
        "chi_params",
    );
    let paths: Vec<String> = got.into_iter().map(|r| r.1).collect();
    assert_eq!(paths, ["/users/{}", "/n/{}", "/files/{}"]);
}

#[test]
fn chi_route_closures_prefix_their_routes_and_nest() {
    let got = chi_rows(
        &[CHI_LIST],
        &[
            "r := chi.NewRouter()",
            "r.Route(\"/api\", func(r chi.Router) {",
            "\tr.Get(\"/users\", list)",
            "\tr.Route(\"/v1\", func(r chi.Router) {",
            "\t\tr.Get(\"/x\", list)",
            "\t})",
            "})",
        ],
        "chi_route",
    );
    let want = vec![
        rr("GET", "/api/users", Some("list"), "chi"),
        rr("GET", "/api/v1/x", Some("list"), "chi"),
    ];
    assert_eq!(got, want);
}

#[test]
fn chi_mount_applies_its_prefix_to_a_local_router() {
    let got = chi_rows(
        &[CHI_LIST],
        &[
            "admin := chi.NewRouter()",
            "admin.Get(\"/users\", list)",
            "r := chi.NewRouter()",
            "r.Mount(\"/admin\", admin)",
        ],
        "chi_mount",
    );
    assert_eq!(got, vec![rr("GET", "/admin/users", Some("list"), "chi")]);
}

#[test]
fn chi_with_chains_and_group_closures_add_no_prefix() {
    let got = chi_rows(
        &[
            CHI_LIST,
            "func mw(next http.Handler) http.Handler { return next }",
            "",
        ],
        &[
            "r := chi.NewRouter()",
            "r.With(mw).Get(\"/w\", list)",
            "r.Group(func(r chi.Router) {",
            "\tr.Get(\"/g\", list)",
            "})",
        ],
        "chi_with",
    );
    let want = vec![
        rr("GET", "/w", Some("list"), "chi"),
        rr("GET", "/g", Some("list"), "chi"),
    ];
    assert_eq!(got, want);
}

#[test]
fn files_without_a_framework_import_give_nothing() {
    let s = src(&[
        "package main",
        "",
        "func main() {",
        "\tr := newRouter()",
        "\tr.Get(\"/x\", list)",
        "\tr.GET(\"/y\", list)",
        "}",
    ]);
    assert_eq!(rows(&[("src/a.go", &s)], "gc_noimp"), Vec::<Row>::new());
}
