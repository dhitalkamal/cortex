// test-runner globals (describe, it, before...) are ambient only in test files
// of a package whose package.json lists the runner; anywhere else they are
// still unresolved.
use cortex_core::Engine;

const MOCHA_PKG: &str = r#"{ "name": "app", "devDependencies": { "mocha": "^10.0.0" } }"#;
const PLAIN_PKG: &str = r#"{ "name": "mocha", "dependencies": { "left-pad": "1.0.0" } }"#;
const SPEC: &str =
    "describe('x', function () {\n  before(function () {});\n  it('works', function () {});\n});\n";

// load files as one program and return every diagnostic message
fn load(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn mocha_globals_resolve_in_test_dir() {
    let got = load(&[("/p/package.json", MOCHA_PKG), ("/p/test/a.js", SPEC)]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn mocha_globals_resolve_in_dot_test_file() {
    let got = load(&[("/p/package.json", MOCHA_PKG), ("/p/src/a.test.js", SPEC)]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn no_runner_in_package_json_keeps_them_unresolved() {
    let got = load(&[("/p/package.json", PLAIN_PKG), ("/p/test/a.js", SPEC)]);
    assert!(got.iter().any(|m| m.contains("`describe`")), "{got:?}");
}

#[test]
fn production_code_does_not_get_test_globals() {
    let got = load(&[
        ("/p/package.json", MOCHA_PKG),
        ("/p/lib/a.js", "function f() { return it; }\nf();\n"),
    ]);
    assert!(got.iter().any(|m| m.contains("`it`")), "{got:?}");
}

#[test]
fn runner_of_a_sibling_package_does_not_apply() {
    // a runner in an ancestor package.json is inherited by nested packages
    // (workspace hoisting), but a sibling package's runner is not
    let got = load(&[
        ("/p/mocha-pkg/package.json", MOCHA_PKG),
        ("/p/other/package.json", PLAIN_PKG),
        ("/p/other/test/a.js", SPEC),
    ]);
    assert!(got.iter().any(|m| m.contains("`describe`")), "{got:?}");
}

#[test]
fn jest_adds_expect_but_not_mocha_hooks() {
    let pkg = r#"{ "devDependencies": { "jest": "29" } }"#;
    let ok = load(&[
        ("/p/package.json", pkg),
        ("/p/test/a.js", "test('a', () => { expect(1).toBe(1); });\n"),
    ]);
    assert_eq!(ok, Vec::<String>::new());
    let bad = load(&[
        ("/p/package.json", pkg),
        ("/p/test/a.js", "before(() => {});\n"),
    ]);
    assert!(bad.iter().any(|m| m.contains("`before`")), "{bad:?}");
}

#[test]
fn node_timer_globals_resolve() {
    let got = load(&[("/p/a.js", "function f() { setImmediate(f); }\nf();\n")]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn react_global_resolves_when_package_json_lists_react() {
    let pkg = r#"{ "dependencies": { "react": "19" } }"#;
    let src = "export function H(): React.ReactElement { return null as any; }\n";
    let ok = load(&[("/p/package.json", pkg), ("/p/src/h.tsx", src)]);
    assert_eq!(ok, Vec::<String>::new());
    let bad = load(&[("/p/package.json", PLAIN_PKG), ("/p/src/h.tsx", src)]);
    assert!(bad.iter().any(|m| m.contains("`React`")), "{bad:?}");
}
