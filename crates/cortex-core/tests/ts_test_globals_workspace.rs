// runner globals also reach test files of a workspace package whose own
// package.json does not list the runner, when an ancestor package.json lists
// it or a runner config file sits above. production files never get them.
use cortex_core::Engine;

const ROOT_VITEST: &str = r#"{ "name": "root", "devDependencies": { "vitest": "1.0.0" } }"#;
const SUB_PKG: &str = r#"{ "name": "sub", "dependencies": { "left-pad": "1.0.0" } }"#;
const SPEC: &str = "describe('x', () => {\n  it('works', () => {\n    expect(1).toBe(1)\n    vi.fn()\n    expectTypeOf(1).toBeNumber()\n  })\n})\n";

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
fn ancestor_package_runner_covers_nested_package_tests() {
    let got = load(&[
        ("/r/package.json", ROOT_VITEST),
        ("/r/adapters/a/package.json", SUB_PKG),
        ("/r/adapters/a/src/a.test.ts", SPEC),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn runner_config_file_enables_globals_in_test_files() {
    let got = load(&[
        ("/r/package.json", SUB_PKG),
        ("/r/vitest.config.ts", "export default {}\n"),
        ("/r/src/a.spec.ts", SPEC),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn jest_config_enables_jest_globals() {
    let got = load(&[
        ("/r/package.json", SUB_PKG),
        ("/r/jest.config.js", "module.exports = {}\n"),
        (
            "/r/__tests__/a.js",
            "describe('x', () => { it('y', () => { expect(1).toBe(1) }) })\n",
        ),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn production_files_still_flag_runner_globals() {
    let got = load(&[
        ("/r/package.json", ROOT_VITEST),
        ("/r/vitest.config.ts", "export default {}\n"),
        ("/r/src/a.ts", "export function f() { return expect(1) }\n"),
    ]);
    assert!(got.iter().any(|m| m.contains("`expect`")), "{got:?}");
}

#[test]
fn sibling_package_runner_does_not_leak() {
    let got = load(&[
        ("/r/package.json", SUB_PKG),
        ("/r/a/package.json", ROOT_VITEST),
        ("/r/b/package.json", SUB_PKG),
        ("/r/b/src/b.test.ts", SPEC),
    ]);
    assert!(got.iter().any(|m| m.contains("`expect`")), "{got:?}");
}

#[test]
fn no_runner_anywhere_keeps_unresolved() {
    let got = load(&[("/r/package.json", SUB_PKG), ("/r/src/a.test.ts", SPEC)]);
    assert!(got.iter().any(|m| m.contains("`expect`")), "{got:?}");
}
