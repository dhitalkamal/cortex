// generic type parameters bind as types inside their declaration, and the
// typescript built-in types and common runtime globals resolve with no
// definition. made-up names are still reported.
use cortex_core::Engine;

// open a file under the given name and return every diagnostic message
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

// the same source must be clean as plain ts and as tsx
fn assert_clean_in_ts_and_tsx(src: &str) {
    for path in ["m.ts", "m.tsx"] {
        assert_eq!(
            messages_in(path, src),
            Vec::<String>::new(),
            "{path}: {src}"
        );
    }
}

// exactly one diagnostic, an unresolved one naming `name`
fn assert_one_unresolved(path: &str, src: &str, name: &str) {
    let got = messages_in(path, src);
    assert_eq!(got.len(), 1, "{path}: want one diagnostic: {got:?}");
    assert!(
        got[0].contains("unresolved") && got[0].contains(name),
        "{path}: want unresolved {name}: {got:?}"
    );
}

// part a: generic type parameters

#[test]
fn function_type_param_binds_in_signature() {
    assert_clean_in_ts_and_tsx("export function f<T>(x: T): T { return x; }\n");
}

#[test]
fn class_type_param_binds_in_field() {
    assert_clean_in_ts_and_tsx("export class C<T> { v: T; }\n");
}

#[test]
fn interface_type_param_binds_in_member() {
    assert_clean_in_ts_and_tsx("export interface I<T> { v: T; }\n");
}

#[test]
fn type_alias_type_param_binds_in_body() {
    assert_clean_in_ts_and_tsx("export type A<T> = T[];\n");
}

#[test]
fn tsx_arrow_with_trailing_comma_type_param_binds() {
    let src = "export const g = <T,>(x: T) => x;\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}

#[test]
fn ts_arrow_type_param_binds() {
    let src = "export const g = <T>(x: T) => x;\n";
    assert_eq!(messages_in("m.ts", src), Vec::<String>::new());
}

#[test]
fn constrained_type_param_binds_and_constraint_resolves() {
    assert_clean_in_ts_and_tsx(
        "interface Foo { a: number; }\nexport function f<T extends Foo>(x: T): T { return x; }\n",
    );
}

#[test]
fn defaulted_type_param_binds() {
    assert_clean_in_ts_and_tsx("export interface I<T = string> { v: T; }\n");
}

#[test]
fn multiple_type_params_all_bind() {
    assert_clean_in_ts_and_tsx("export function f<K, V>(k: K, v: V): V { return v; }\n");
}

#[test]
fn method_type_param_binds_in_method() {
    assert_clean_in_ts_and_tsx("export class C { m<U>(u: U): U { return u; } }\n");
}

#[test]
fn type_param_used_outside_its_declaration_is_unresolved() {
    for path in ["m.ts", "m.tsx"] {
        assert_one_unresolved(path, "function f<T>() {}\nlet y: T;\n", "T");
    }
}

#[test]
fn sibling_type_params_do_not_leak() {
    for path in ["m.ts", "m.tsx"] {
        assert_one_unresolved(
            path,
            "function f<T>(x: T) { return x; }\nfunction g(y: T) { return y; }\n",
            "T",
        );
    }
}

// part b: built-in types

#[test]
fn primitive_types_resolve_without_definition() {
    assert_clean_in_ts_and_tsx(
        "let a: string; let b: number; let c: boolean; let d: any; let e: unknown;\n\
         let f: never; let g: void; let h: object; let i: undefined; let j: null;\n\
         let k: symbol; let l: bigint;\n",
    );
}

#[test]
fn utility_types_resolve_without_definition() {
    assert_clean_in_ts_and_tsx(
        "interface P { a: number; b: string; }\n\
         let a: Record<string, number>; let b: Partial<P>; let c: Required<P>;\n\
         let d: Readonly<P>; let e: Pick<P, 'a'>; let f: Omit<P, 'a'>;\n\
         let g: Exclude<string, number>; let h: Extract<string, number>;\n\
         let i: NonNullable<string>; let j: ReturnType<() => number>;\n\
         let k: Parameters<(x: number) => void>;\n",
    );
}

#[test]
fn builtin_class_types_resolve_without_definition() {
    assert_clean_in_ts_and_tsx(
        "let a: Array<number>; let b: ReadonlyArray<number>; let c: Map<string, number>;\n\
         let d: Set<string>; let e: WeakMap<object, number>; let f: Date;\n\
         let g: Error; let h: RegExp; let i: Promise<number>;\n",
    );
}

#[test]
fn nested_generic_builtin_args_resolve() {
    assert_clean_in_ts_and_tsx("let v: Promise<Record<string, number[]>>;\n");
}

#[test]
fn made_up_type_is_still_unresolved() {
    for path in ["m.ts", "m.tsx"] {
        assert_one_unresolved(path, "let v: Nope;\n", "Nope");
    }
}

// part c: runtime globals

#[test]
fn console_json_and_math_resolve() {
    assert_clean_in_ts_and_tsx("const s = '';\nconsole.log(1);\nJSON.parse(s);\nMath.max(1, 2);\n");
}

#[test]
fn timer_globals_resolve_as_call_targets() {
    assert_clean_in_ts_and_tsx(
        "setTimeout(() => 1, 5);\nclearTimeout(1);\nsetInterval(() => 1, 5);\nclearInterval(1);\n",
    );
}

#[test]
fn browser_globals_resolve_as_member_bases() {
    assert_clean_in_ts_and_tsx(
        "window.x;\ndocument.y;\nlocalStorage.getItem('a');\nsessionStorage.getItem('a');\n\
         navigator.userAgent;\nlocation.href;\n",
    );
}

#[test]
fn fetch_and_structured_clone_resolve_as_call_targets() {
    assert_clean_in_ts_and_tsx(
        "fetch('/a');\nrequestAnimationFrame(() => 1);\nstructuredClone({});\n",
    );
}

#[test]
fn constructor_globals_resolve_as_member_bases_and_calls() {
    assert_clean_in_ts_and_tsx(
        "Object.keys({});\nNumber(1);\nString(1);\nBoolean(1);\nSymbol('a');\n\
         Array.from([]);\nPromise.resolve(1);\nDate.now();\nError('x');\n\
         Intl.DateTimeFormat();\nprocess.env;\nglobalThis.x;\n",
    );
}

#[test]
fn url_globals_resolve_as_member_bases() {
    assert_clean_in_ts_and_tsx("URL.canParse('a');\nURLSearchParams.x;\nFormData.x;\n");
}

#[test]
fn made_up_global_is_still_unresolved() {
    for path in ["m.ts", "m.tsx"] {
        assert_one_unresolved(path, "nope.x;\n", "nope");
    }
}
