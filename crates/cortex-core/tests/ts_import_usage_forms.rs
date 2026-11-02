// an import counts as used in any ordinary value position, in .ts and .tsx.
// each case is a body that uses the imported `foo`; all failing forms are
// collected so one run names every false "unused import".
use cortex_core::Engine;

// all "unused import" messages for a single loaded file.
fn check(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
        .graph()
        .diagnostics()
        .iter()
        .filter(|d| d.message.contains("unused import"))
        .map(|d| d.message.clone())
        .collect()
}

// shared declarations so bodies can mention bar, c, x, n, o without errors
const PRELUDE: &str =
    "import { foo } from 'x';\ndeclare const bar: any, c: any, x: any, n: any, o: any;\n";

const BOTH: &[&str] = &["ts", "tsx"];

// run every body once per ext; return the failing "ext: body -> got" labels.
fn failing(bodies: &[&str], exts: &[&str]) -> Vec<String> {
    let mut bad = Vec::new();
    for ext in exts {
        for body in bodies {
            let src = format!("{PRELUDE}{body}\n");
            let got = check(&format!("m.{ext}"), &src);
            if !got.is_empty() {
                bad.push(format!("{ext}: {body} -> {got:?}"));
            }
        }
    }
    bad
}

fn assert_all_used(bodies: &[&str], exts: &[&str]) {
    assert_eq!(failing(bodies, exts), Vec::<String>::new());
}

// the import must be reported exactly once for this body, in both exts.
fn assert_unused(body: &str) {
    let src = format!("{PRELUDE}{body}\n");
    for ext in BOTH {
        assert_eq!(
            check(&format!("m.{ext}"), &src),
            vec!["unused import `foo`".to_string()],
            "{ext}: {body}"
        );
    }
}

#[test]
fn import_in_return_and_assignment_forms_is_used() {
    assert_all_used(
        &[
            "export function f() { return foo; }",
            "const a = foo;",
            "let a = foo;",
            "let a; a = foo;",
            "o.x = foo;",
            "n += foo;",
            "export const y = foo;",
            "export default foo;",
            "export default [foo];",
        ],
        BOTH,
    );
}

#[test]
fn import_in_operator_forms_is_used() {
    assert_all_used(
        &[
            "foo + 1;",
            "1 + foo;",
            "foo == 1;",
            "-foo;",
            "!foo;",
            "foo && bar;",
            "c && foo;",
            "c || foo;",
            "x ?? foo;",
            "c ? foo : 1;",
            "foo ? 1 : 2;",
            "async function f() { await foo; }",
            "(foo);",
            "foo!;",
            "foo as any;",
            "foo satisfies any;",
            "typeof foo === 'x';",
            "'x' in foo;",
            "x instanceof foo;",
            "void foo;",
            "foo[0];",
        ],
        BOTH,
    );
}

#[test]
fn import_in_container_forms_is_used() {
    assert_all_used(
        &[
            "[foo];",
            "const a = { k: foo };",
            "const a = { [foo]: 1 };",
            "[...foo];",
            "({ ...foo });",
            "bar(...foo);",
            "`${foo}`;",
        ],
        BOTH,
    );
}

#[test]
fn import_in_default_and_destructuring_forms_is_used() {
    assert_all_used(
        &[
            "const g = (a = foo) => a;",
            "function f(a = foo) {}",
            "const { a = foo } = {};",
            "const [a] = foo;",
            "const { a } = foo;",
        ],
        BOTH,
    );
}

#[test]
fn import_in_control_flow_forms_is_used() {
    assert_all_used(
        &[
            "if (foo) {}",
            "while (foo) {}",
            "switch (foo) { case foo: break; }",
            "for (const v of foo) {}",
            "for (const k in foo) {}",
            "function f() { throw foo; }",
            "const g = () => foo;",
            "class K { x = foo }",
            "enum E { A = foo }",
            "@foo class K {}",
        ],
        BOTH,
    );
}

#[test]
fn import_as_type_qualifier_is_used() {
    assert_all_used(&["let a: foo.T;"], BOTH);
}

#[test]
fn import_only_in_effect_dependency_array_is_used() {
    assert_all_used(&["useEffect(() => {}, [foo]);"], BOTH);
}

#[test]
fn import_in_jsx_value_forms_is_used() {
    assert_all_used(
        &[
            "const el = <A {...foo} />;",
            "const el = <A b={() => foo} />;",
            "const el = <A>{c ? foo : null}</A>;",
            "const el = <A>{foo}</A>;",
        ],
        &["tsx"],
    );
}

#[test]
fn unrelated_local_with_similar_name_leaves_import_unused() {
    assert_unused("const foo2 = 1; foo2.x;");
}

#[test]
fn property_name_key_and_string_are_not_uses() {
    assert_unused("o.foo; const a = { foo: 1 }; const s = 'foo';");
}

#[test]
fn shadowing_local_leaves_import_unused() {
    assert_unused("export function f() { const foo = 1; return foo; }");
}
