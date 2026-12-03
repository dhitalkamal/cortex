// globals hono's tree used that cortex did not know: vitest's `assert`, and
// the lib.dom names BinaryType and HTMLTitleElement.
use cortex_core::Engine;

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

const VITEST: &str = r#"{ "name": "r", "devDependencies": { "vitest": "1.0.0" } }"#;
const SPEC: &str = "describe('x', () => {\n  it('y', () => {\n    assert.fail('no')\n  })\n})\n";

#[test]
fn vitest_assert_global_in_test_file() {
    let got = load(&[("/r/package.json", VITEST), ("/r/src/a.test.ts", SPEC)]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn assert_stays_unresolved_in_production_file() {
    let got = load(&[
        ("/r/package.json", VITEST),
        (
            "/r/src/a.ts",
            "export function f() {\n  assert.fail('no')\n}\n",
        ),
    ]);
    assert!(got.iter().any(|m| m.contains("`assert`")), "{got:?}");
}

#[test]
fn dom_names_binary_type_and_title_element() {
    let src =
        "export class W {\n  binaryType: BinaryType = 'arraybuffer'\n  t?: HTMLTitleElement\n}\n";
    let got = load(&[("/r/src/w.ts", src)]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn dom_cache_type() {
    let got = load(&[("/r/src/c.ts", "export type F = (cache: Cache) => void\n")]);
    assert_eq!(got, Vec::<String>::new());
}
