// `N.member` / `N.Type` where N is a namespace declared in the project (not an
// import of a module) uses that namespace member, also across files; an
// unknown or outside qualifier stays quiet instead of becoming an error.
use cortex_core::Engine;

fn load(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
    );
    engine
}

fn messages(engine: &Engine) -> Vec<String> {
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

// total uses (precise) of the named definition via the resolution maps
fn uses(engine: &Engine, file: &str, name: &str) -> usize {
    let id = engine.id_of(file).unwrap();
    let g = engine.graph();
    let def = g
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == name)
        .unwrap_or_else(|| panic!("no def {name}"));
    let res = cortex_core::index::Index::new(g).resolve_all();
    res.use_count(&def)
}

const NS: &str = "export declare namespace Std {\n  export interface Props { a: string }\n  export type Input = string;\n  export function make(): number;\n}\n";

#[test]
fn type_through_local_namespace_is_a_use() {
    let e = load(&[
        ("src/std.ts", NS),
        ("src/use.ts", "import { Std } from './std.js';\nexport const x: Std.Props = { a: '' };\nexport type I = Std.Input;\n"),
    ]);
    assert!(uses(&e, "src/std.ts", "Props") > 0);
    assert!(uses(&e, "src/std.ts", "Input") > 0);
    assert_eq!(uses(&e, "src/std.ts", "make"), 0);
}

#[test]
fn value_member_through_local_namespace_is_a_use() {
    let e = load(&[
        ("src/std.ts", "export namespace U {\n  export function make(): number { return 1; }\n  export function other(): number { return 2; }\n}\n"),
        ("src/use.ts", "import { U } from './std.js';\nexport const x = U.make();\n"),
    ]);
    assert!(uses(&e, "src/std.ts", "make") > 0);
    assert_eq!(uses(&e, "src/std.ts", "other"), 0);
}

#[test]
fn same_file_namespace_use() {
    let e = load(&[(
        "a.ts",
        "namespace N {\n  export type T = string;\n}\nexport const v: N.T = '';\n",
    )]);
    assert!(uses(&e, "a.ts", "T") > 0);
}

#[test]
fn member_of_a_different_namespace_is_not_a_use() {
    let e = load(&[(
        "a.ts",
        "namespace A {\n  export type T = string;\n}\nnamespace B {\n  export type T = number;\n}\nexport const v: B.T = 1;\n",
    )]);
    let id = e.id_of("a.ts").unwrap();
    let g = e.graph();
    let res = cortex_core::index::Index::new(g).resolve_all();
    let counts: Vec<(usize, usize)> = g
        .definitions()
        .into_iter()
        .filter(|d| d.file == id && d.name == "T")
        .map(|d| (d.start_byte, res.use_count(&d)))
        .collect();
    assert_eq!(counts.len(), 2);
    assert_eq!(counts.iter().filter(|c| c.1 > 0).count(), 1, "{counts:?}");
}

#[test]
fn outside_qualifiers_stay_quiet() {
    let e = load(&[(
        "a.ts",
        "export function f(r: React.ReactNode, o: Foo.Bar) { return JSON.stringify(r) + Math.max(1) + o; }\n",
    )]);
    let m = messages(&e);
    assert!(
        !m.iter()
            .any(|x| x.contains("ReactNode") || x.contains("Bar") || x.contains("stringify")),
        "{m:?}"
    );
}

#[test]
fn javascript_member_access_still_loads() {
    let e = load(&[("a.js", "const o = { f() {} };\no.f();\n")]);
    assert_eq!(messages(&e), Vec::<String>::new());
}

#[test]
fn formatting_and_comments_do_not_matter() {
    let src = "export namespace /* the api */ Api\n\n\n{\n  // members\n  export type T = string;\n}\nexport const v: Api.T = '';\n";
    let e = load(&[("a.ts", src)]);
    assert!(uses(&e, "a.ts", "T") > 0);
}

#[test]
fn nested_namespace_member_belongs_to_the_innermost() {
    let src = "namespace Outer {\n  export namespace Inner {\n    export type T = string;\n  }\n  export type U = number;\n}\nexport const a: Outer.Inner.T = '';\nexport const b: Outer.U = 1;\n";
    let e = load(&[("a.ts", src)]);
    assert!(uses(&e, "a.ts", "U") > 0);
}

#[test]
fn dotted_namespace_name_uses_the_last_segment() {
    let e = load(&[(
        "a.ts",
        "namespace A.B {\n  export type T = string;\n}\nexport const v: B.T = '';\n",
    )]);
    assert!(uses(&e, "a.ts", "T") > 0);
}

#[test]
fn definition_inside_a_function_in_a_namespace_is_not_a_member() {
    let src = "namespace N {\n  export function f() {\n    type T = string;\n    return 1;\n  }\n}\nexport const v: N.T = '';\n";
    let e = load(&[("a.ts", src)]);
    assert_eq!(uses(&e, "a.ts", "T"), 0);
}

#[test]
fn namespace_members_are_not_methods() {
    let e = load(&[(
        "a.ts",
        "namespace N {\n  export function make() { return 1; }\n}\nexport const v = N.make();\n",
    )]);
    let id = e.id_of("a.ts").unwrap();
    let d = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == "make")
        .unwrap();
    assert_ne!(d.kind, cortex_core::SymbolKind::Method);
}
