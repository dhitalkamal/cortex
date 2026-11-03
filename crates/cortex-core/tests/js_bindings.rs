// plain javascript local bindings: params, var/const/let, require results,
// arrow params and catch names resolve inside their scope, made-up names
// are still reported.
use cortex_core::Engine;

fn messages_in(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open(path, src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn assert_clean(src: &str) {
    assert_eq!(messages_in("m.js", src), Vec::<String>::new(), "{src}");
}

#[test]
fn function_params_bind() {
    assert_clean("function h(req, res, next) { res.send(req); next(); }\nh(1, 2, 3);\n");
}

#[test]
fn function_expression_and_arrow_params_bind() {
    assert_clean(
        "const f = function (a, b) { return a.x + b.y; };\n\
         const g = (c, d = 1, ...rest) => c.n + d.n + rest.length;\n\
         const k = e => e.v;\nf(); g(); k();\n",
    );
}

#[test]
fn var_and_require_bind() {
    assert_clean(
        "var app = require('express')();\n\
         const path = require('path');\n\
         app.get(path.join('a'), function () {});\n",
    );
}

#[test]
fn destructured_params_and_catch_bind() {
    assert_clean(
        "function f({ a, b: c }, [d]) { try { a.x(c, d); } catch (err) { err.m(); } }\nf();\n",
    );
}

#[test]
fn unknown_name_is_still_reported() {
    let got = messages_in("m.js", "function f(a) { return a.x + nope.y; }\nf();\n");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("nope"), "{got:?}");
}

#[test]
fn bare_identifier_use_is_checked() {
    let got = messages_in("m.js", "function f() { return missing; }\nf();\n");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("missing"), "{got:?}");
}

// browser and node globals are ambient in every js file: a script outside any
// node package has no package.json to declare them, and the same names are
// real globals in both hosts
#[test]
fn browser_globals_resolve_in_plain_script() {
    assert_clean(
        "const el = document.getElementById('x');\nwindow.addEventListener('load', () => console.log(el, navigator.userAgent));\n",
    );
}
