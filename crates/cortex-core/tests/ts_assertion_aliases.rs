// type-level assertion aliases (`type verify = Expect<Equal<A, B>>`) exist for
// the compile-time check, so nobody names them. Real unused aliases still count.
use cortex_core::{Engine, Severity};

fn warnings(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| d.message)
        .collect()
}

const HELPERS: &str =
    "type Equal<A, B> = A extends B ? true : false;\ntype Expect<T extends true> = T;\n";

#[test]
fn local_expect_equal_alias_is_not_unused() {
    let src = format!(
        "{HELPERS}export function t() {{\n  const n = 1;\n  type verify = Expect<Equal<number, typeof n>>;\n}}\n"
    );
    assert_eq!(warnings("a.test.ts", &src), Vec::<String>::new());
}

#[test]
fn top_level_assertion_alias_is_not_unused() {
    let src = format!("{HELPERS}type check = Expect<Equal<1, 1>>;\nexport const x = 1;\n");
    assert_eq!(warnings("a.test-d.ts", &src), Vec::<String>::new());
}

#[test]
fn qualified_assert_helper_is_not_unused() {
    let src = "import * as util from './u';\nexport function t() {\n  type ok = util.AssertEqual<1, 1>;\n}\n";
    let got = warnings("a.test.ts", src);
    assert!(!got.iter().any(|m| m.contains("`ok`")), "{got:?}");
}

#[test]
fn plain_unused_alias_in_test_file_is_still_reported() {
    let src = format!(
        "{HELPERS}export function t() {{\n  const n = 1;\n  type Actual = ReturnType<typeof n>;\n}}\n"
    );
    let got = warnings("a.test.ts", &src);
    assert!(got.iter().any(|m| m.contains("`Actual`")), "{got:?}");
}

#[test]
fn plain_unused_top_level_alias_is_still_reported() {
    let src = "type Orphan = Array<string>;\nexport const x = 1;\n";
    let got = warnings("m.ts", src);
    assert!(got.iter().any(|m| m.contains("`Orphan`")), "{got:?}");
}

// `Expected...` and `Assertion...` are ordinary type names, not assertion helpers
#[test]
fn alias_of_expected_or_assertion_named_type_is_still_reported() {
    let src = "type ExpectedShape<T> = T;\ntype AssertionError<T> = T;\ntype Res = ExpectedShape<string>;\ntype Err = AssertionError<number>;\nexport const x = 1;\n";
    let got = warnings("m.ts", src);
    assert!(got.iter().any(|m| m.contains("`Res`")), "{got:?}");
    assert!(got.iter().any(|m| m.contains("`Err`")), "{got:?}");
}
