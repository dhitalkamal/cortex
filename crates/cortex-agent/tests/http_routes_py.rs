//! http_routes on flask: decorators, methods, params, receivers, blueprints, robustness.
#[path = "common/http_routes.rs"]
mod routes;

use cortex_agent::{HttpRoute, RouteHandler};
use routes::*;

const HEAD: [&str; 2] = ["from flask import Flask", "app = Flask(__name__)"];

fn app_src(body: &[&str]) -> String {
    let mut lines: Vec<&str> = HEAD.to_vec();
    lines.extend_from_slice(body);
    src(&lines)
}

fn fl(m: &str, t: &str, h: &str) -> Row {
    rr(m, t, Some(h), "flask")
}

fn one(source: &str, tag: &str) -> Vec<Row> {
    rows(&[("app.py", source)], tag)
}

#[test]
fn a_plain_route_is_a_get_on_the_decorated_def() {
    let s = app_src(&[
        "@app.route(\"/users\")",
        "def list_users():",
        "    return []",
    ]);
    assert_eq!(one(&s, "f_plain"), vec![fl("GET", "/users", "list_users")]);
}

#[test]
fn methods_yield_one_route_per_method_in_any_collection_or_case() {
    let s = app_src(&[
        "@app.route(\"/a\", methods=[\"GET\", \"POST\"])",
        "def a():",
        "    pass",
        "@app.route(\"/b\", methods=(\"put\", \"delete\"))",
        "def b():",
        "    pass",
        "@app.route(\"/c\", methods={\"PATCH\"})",
        "def c():",
        "    pass",
    ]);
    let want = vec![
        fl("GET", "/a", "a"),
        fl("POST", "/a", "a"),
        fl("PUT", "/b", "b"),
        fl("DELETE", "/b", "b"),
        fl("PATCH", "/c", "c"),
    ];
    assert_eq!(one(&s, "f_methods"), want);
}

#[test]
fn flask_two_shortcuts_are_routes() {
    let s = app_src(&[
        "@app.get(\"/x\")",
        "def read_x():",
        "    pass",
        "@app.post(\"/x\")",
        "def write_x():",
        "    pass",
    ]);
    let want = vec![fl("GET", "/x", "read_x"), fl("POST", "/x", "write_x")];
    assert_eq!(one(&s, "f_short"), want);
}

#[test]
fn converters_and_bare_params_become_placeholders() {
    let s = app_src(&[
        "@app.route(\"/u/<int:id>\")",
        "def u(id):",
        "    pass",
        "@app.route(\"/v/<id>/w\")",
        "def v(id):",
        "    pass",
        "@app.route(\"/f/<path:p>\")",
        "def f(p):",
        "    pass",
    ]);
    let got: Vec<String> = one(&s, "f_params").into_iter().map(|r| r.1).collect();
    assert_eq!(got, ["/u/{}", "/v/{}/w", "/f/{}"]);
}

#[test]
fn receivers_that_are_not_flask_apps_are_not_routes() {
    let s = src(&[
        "from flask import Flask",
        "app = Flask(__name__)",
        "router = make_router()",
        "@router.route(\"/x\")",
        "def x():",
        "    pass",
        "@other.get(\"/y\")",
        "def y():",
        "    pass",
    ]);
    assert_eq!(one(&s, "f_recv"), vec![]);
}

#[test]
fn other_decorators_above_or_below_do_not_hide_the_route() {
    let s = app_src(&[
        "@app.route(\"/a\")",
        "@login_required",
        "def a():",
        "    pass",
        "@login_required",
        "@app.route(\"/b\")",
        "def b():",
        "    pass",
    ]);
    let want = vec![fl("GET", "/a", "a"), fl("GET", "/b", "b")];
    assert_eq!(one(&s, "f_stack"), want);
}

#[test]
fn two_route_decorators_on_one_function_give_two_routes() {
    let s = app_src(&[
        "@app.route(\"/a\")",
        "@app.route(\"/b\")",
        "def h():",
        "    pass",
    ]);
    assert_eq!(
        one(&s, "f_twice"),
        vec![fl("GET", "/a", "h"), fl("GET", "/b", "h")]
    );
}

const BP: &str = "bp = Blueprint(\"users\", __name__, url_prefix=\"/users\")";

fn bp_src(body: &[&str]) -> String {
    let mut lines = vec![
        "from flask import Flask, Blueprint",
        "app = Flask(__name__)",
        BP,
        "@bp.route(\"/<int:id>\")",
        "def get_user(id):",
        "    pass",
    ];
    lines.extend_from_slice(body);
    src(&lines)
}

#[test]
fn a_registered_blueprint_applies_its_own_prefix() {
    let s = bp_src(&["app.register_blueprint(bp)"]);
    assert_eq!(one(&s, "b_own"), vec![fl("GET", "/users/{}", "get_user")]);
}

#[test]
fn register_blueprint_url_prefix_overrides_the_blueprint_prefix() {
    let s = bp_src(&["app.register_blueprint(bp, url_prefix=\"/api\")"]);
    assert_eq!(
        one(&s, "b_override"),
        vec![fl("GET", "/api/{}", "get_user")]
    );
}

#[test]
fn an_unregistered_blueprint_keeps_its_own_prefix() {
    assert_eq!(
        one(&bp_src(&[]), "b_unreg"),
        vec![fl("GET", "/users/{}", "get_user")]
    );
}

fn bp_module() -> String {
    src(&[
        "from flask import Blueprint",
        BP,
        "@bp.route(\"/<int:id>\")",
        "def get_user(id):",
        "    pass",
    ])
}

#[test]
fn a_blueprint_imported_relatively_is_resolved() {
    let main = src(&[
        "from flask import Flask",
        "from .users import bp",
        "app = Flask(__name__)",
        "app.register_blueprint(bp, url_prefix=\"/api\")",
    ]);
    let users = bp_module();
    let files = [
        ("app/__init__.py", ""),
        ("app/main.py", main.as_str()),
        ("app/users.py", users.as_str()),
    ];
    assert_eq!(
        rows(&files, "b_rel"),
        vec![fl("GET", "/api/{}", "get_user")]
    );
}

#[test]
fn a_blueprint_imported_absolutely_is_resolved() {
    let main = src(&[
        "from flask import Flask",
        "from app.users import bp",
        "app = Flask(__name__)",
        "app.register_blueprint(bp)",
    ]);
    let users = bp_module();
    let files = [
        ("app/__init__.py", ""),
        ("app/main.py", main.as_str()),
        ("app/users.py", users.as_str()),
    ];
    assert_eq!(
        rows(&files, "b_abs"),
        vec![fl("GET", "/users/{}", "get_user")]
    );
}

#[test]
fn positions_point_at_the_at_sign_and_the_def_name() {
    let s = src(&[
        "from flask import Flask",
        "app = Flask(__name__)",
        "@app.route(\"/a\")",
        "def a():",
        "    return 1",
        "if True:",
        "    @app.get(\"/b\")",
        "    def b():",
        "        return 2",
    ]);
    let (got, root) = full(&[("app.py", &s)], "f_pos");
    let path = root.join("app.py").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(&root);
    let route = |m: &str, t: &str, h: &str, hl, hc, line, column| HttpRoute {
        method: m.to_string(),
        path_template: t.to_string(),
        handler: Some(RouteHandler {
            name: h.to_string(),
            path: path.clone(),
            line: hl,
            column: hc,
        }),
        path: path.clone(),
        line,
        column,
        framework: "flask".to_string(),
    };
    let want = vec![
        route("GET", "/a", "a", 4, 5, 3, 1),
        route("GET", "/b", "b", 8, 9, 7, 5),
    ];
    assert_eq!(got, want);
}

#[test]
fn two_loads_give_the_same_ordered_routes() {
    let s = app_src(&[
        "@app.route(\"/b\")",
        "def b():",
        "    pass",
        "@app.route(\"/a\")",
        "def a():",
        "    pass",
    ]);
    let files = [("z.py", s.as_str()), ("a.py", s.as_str())];
    let strip = |v: Vec<HttpRoute>| -> Vec<(String, usize, usize)> {
        v.into_iter()
            .map(|r| (r.path_template, r.line, r.column))
            .collect()
    };
    let first = strip(full(&files, "f_det").0);
    let second = strip(full(&files, "f_det").0);
    assert_eq!(first, second);
    assert_eq!(first.len(), 4);
}
