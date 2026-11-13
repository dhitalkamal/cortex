// scoped (non-top-level) definitions in typescript that are not really unused:
// namespace exports, object-literal members, and a type that shares its name
// with a value (declaration merging).
use cortex_core::{Engine, Severity};

// unused-definition warnings for a source loaded as a whole program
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

#[test]
fn exported_namespace_members_are_api() {
    let src = "export namespace util {\n  export type Id = string;\n  export function f(): void {}\n  export const g = (): void => {};\n}\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn exported_declare_namespace_interface_is_api() {
    let src = "export declare namespace S {\n  export interface Props { a: string }\n}\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn object_literal_methods_and_getters_are_not_unused() {
    let src = "export function run() {\n  return call({\n    handwritten() { return 1; },\n    get self() { return 2; },\n  });\n}\nfunction call(o: object) { return o; }\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn type_sharing_a_value_name_counts_as_used() {
    let src = "export function t() {\n  const a = make();\n  type a = ReturnType<typeof a>;\n  const x: a = a;\n  return x;\n}\nfunction make() { return 1; }\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn local_unused_function_in_exported_function_is_still_reported() {
    let src = "export function outer() {\n  function inner() {}\n  return 1;\n}\n";
    let got = warnings("m.ts", src);
    assert!(got.iter().any(|m| m.contains("inner")), "{got:?}");
}

#[test]
fn unused_function_in_plain_namespace_is_reported() {
    let src = "namespace N {\n  function hidden() {}\n}\nexport const x = 1;\n";
    let got = warnings("m.ts", src);
    assert!(got.iter().any(|m| m.contains("hidden")), "{got:?}");
}

#[test]
fn module_level_type_and_const_with_one_name_merge() {
    let src = "type BENCH = 'a' | 'b';\nconst BENCH: BENCH = (process.env.B as BENCH) || 'a';\nconsole.log(BENCH);\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn interface_merged_with_exported_const_is_exported() {
    let src = "interface Err<T = any> { t: T }\nexport const Err = null as any;\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn constructor_of_a_local_class_is_not_reported() {
    let src = "export function f() {\n  class A extends Object {\n    constructor() { super(); }\n  }\n  return new A();\n}\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn import_is_not_shadowed_by_an_object_method_of_the_same_name() {
    let src =
        "import { zod3 } from './s.js';\nexport const b = { zod3() { return zod3.parse(1); } };\n";
    let got = warnings("m.ts", src);
    assert!(!got.iter().any(|m| m.contains("shadowed")), "{got:?}");
}

#[test]
fn module_augmentation_is_not_a_new_unused_type() {
    let src =
        "declare module 'zod/v4' {\n  interface ZodType { _classic(): string }\n}\nexport {};\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn underscore_prefixed_type_is_intentionally_unused() {
    let src = "export function t() {\n  type _a = string;\n  const _b = 1;\n}\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
}

#[test]
fn underscore_prefixed_import_is_intentionally_unused() {
    let src = "import type { _Check } from './x.js';\nexport const a = 1;\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
    let got = warnings(
        "m.ts",
        "import type { Check } from './x.js';\nexport const a = 1;\n",
    );
    assert!(got.iter().any(|m| m.contains("Check")), "{got:?}");
}

#[test]
fn object_method_named_like_an_import_does_not_hide_its_use() {
    let src =
        "import { zod3 } from './s.js';\nexport const b = { zod3() { return zod3.parse(1); } };\n";
    let got = warnings("m.ts", src);
    assert!(!got.iter().any(|m| m.contains("unused import")), "{got:?}");
}

#[test]
fn function_nested_in_a_method_resolves_by_bare_name() {
    let src = "export class K {\n  run() {\n    function helper() { return 1; }\n    return helper();\n  }\n}\n";
    assert_eq!(warnings("m.ts", src), Vec::<String>::new());
    let got = messages("m.ts", src);
    assert!(got.is_empty(), "{got:?}");
}

// every diagnostic message, errors included
fn messages(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}
