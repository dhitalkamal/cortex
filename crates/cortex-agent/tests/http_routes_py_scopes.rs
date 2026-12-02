//! http_routes: python router variables declared in a function are local to it, and exact duplicates collapse.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

fn templates(files: &[(&str, &str)], tag: &str) -> Vec<String> {
    let mut t: Vec<String> = rows(files, tag).into_iter().map(|r| r.1).collect();
    t.sort();
    t
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn function_local_blueprints_do_not_cross_register() {
    let s = src(&[
        "from flask import Flask, Blueprint",
        "app = Flask(__name__)",
        "def test_one():",
        "    bp = Blueprint(\"bp\", __name__)",
        "    @bp.route(\"/foo\")",
        "    def foo():",
        "        pass",
        "    app.register_blueprint(bp, url_prefix=\"/1\")",
        "def test_two():",
        "    bp = Blueprint(\"bp\", __name__)",
        "    @bp.route(\"/bar\")",
        "    def bar():",
        "        pass",
        "    app.register_blueprint(bp, url_prefix=\"/2\")",
    ]);
    let got = templates(&[("app.py", &s)], "sc_local_bp");
    assert_eq!(got, strs(&["/1/foo", "/2/bar"]));
}

#[test]
fn a_module_level_blueprint_keeps_every_prefixed_variant() {
    let s = src(&[
        "from flask import Flask, Blueprint",
        "app = Flask(__name__)",
        "bp = Blueprint(\"bp\", __name__)",
        "@bp.route(\"/foo\")",
        "def foo():",
        "    pass",
        "app.register_blueprint(bp, url_prefix=\"/a\")",
        "app.register_blueprint(bp, url_prefix=\"/b\")",
    ]);
    let got = templates(&[("app.py", &s)], "sc_mod_twice");
    assert_eq!(got, strs(&["/a/foo", "/b/foo"]));
}

#[test]
fn a_module_level_blueprint_registered_inside_a_function_counts() {
    let s = src(&[
        "from flask import Flask, Blueprint",
        "app = Flask(__name__)",
        "bp = Blueprint(\"bp\", __name__)",
        "@bp.route(\"/foo\")",
        "def foo():",
        "    pass",
        "def setup():",
        "    app.register_blueprint(bp, url_prefix=\"/in\")",
    ]);
    let got = templates(&[("app.py", &s)], "sc_mod_in_fn");
    assert_eq!(got, strs(&["/in/foo"]));
}

#[test]
fn function_local_fastapi_routers_mount_only_their_own_routes() {
    let s = src(&[
        "from fastapi import FastAPI, APIRouter",
        "app = FastAPI()",
        "def one():",
        "    router = APIRouter(prefix=\"/a\")",
        "    @router.get(\"/x\")",
        "    def x():",
        "        pass",
        "    app.include_router(router)",
        "def two():",
        "    router = APIRouter(prefix=\"/a\")",
        "    @router.get(\"/y\")",
        "    def y():",
        "        pass",
        "    app.include_router(router)",
    ]);
    let got = templates(&[("app.py", &s)], "sc_fastapi");
    assert_eq!(got, strs(&["/a/x", "/a/y"]));
}

#[test]
fn a_js_router_mounted_twice_with_the_same_prefix_yields_each_route_once() {
    let s = src(&[
        "import express from \"express\";",
        "const app = express();",
        "const router = express.Router();",
        "function h(req, res) {}",
        "router.get(\"/users\", h);",
        "app.use(\"/api\", router);",
        "app.use(\"/api\", router);",
    ]);
    let got = rows(&[("src/a.js", &s)], "sc_js_dup");
    assert_eq!(got, vec![rr("GET", "/api/users", Some("h"), "express")]);
}

#[test]
fn a_flask_blueprint_registered_twice_with_the_same_prefix_yields_each_route_once() {
    let s = src(&[
        "from flask import Flask, Blueprint",
        "app = Flask(__name__)",
        "bp = Blueprint(\"bp\", __name__)",
        "@bp.route(\"/foo\")",
        "def foo():",
        "    pass",
        "app.register_blueprint(bp, url_prefix=\"/x\")",
        "app.register_blueprint(bp, url_prefix=\"/x\")",
    ]);
    let got = rows(&[("app.py", &s)], "sc_flask_dup");
    assert_eq!(got, vec![rr("GET", "/x/foo", Some("foo"), "flask")]);
}
