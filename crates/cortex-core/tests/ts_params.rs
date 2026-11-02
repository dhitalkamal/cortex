// function, method, arrow, function-expression and catch parameters bind in
// their body, so using them never reports an unresolved reference. the scope
// is the function: a param name used outside it is still unresolved.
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

#[test]
fn plain_function_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export function f(a, b) { return a.x + b.x; }\n");
}

#[test]
fn method_param_binds_in_body() {
    assert_clean_in_ts_and_tsx("export class C { m(x) { return x.y; } }\n");
}

#[test]
fn parenthesized_arrow_param_binds_in_body() {
    assert_clean_in_ts_and_tsx("export const g = (e) => e.x;\n");
}

#[test]
fn single_ident_arrow_param_binds_in_body() {
    assert_clean_in_ts_and_tsx("export const g = e => e.x;\n");
}

#[test]
fn destructured_object_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export const g = ({ path, message }) => path.x + message.x;\n");
}

#[test]
fn renamed_destructured_param_binds_the_new_name() {
    assert_clean_in_ts_and_tsx("export function f({ a: b }) { return b.x; }\n");
}

#[test]
fn array_pattern_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export function f([a, b]) { return a.x + b.x; }\n");
}

#[test]
fn defaulted_param_binds_in_body() {
    assert_clean_in_ts_and_tsx("export function f(x = 1) { return x.y; }\n");
}

#[test]
fn rest_param_binds_in_body() {
    assert_clean_in_ts_and_tsx("export function f(...args) { return args.x; }\n");
}

#[test]
fn typed_and_optional_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export function f(a: string, b?: number) { return [a.x, b.x]; }\n");
}

#[test]
fn object_pattern_with_defaults_binds_in_body() {
    assert_clean_in_ts_and_tsx("export function f({ a = 1, b = 2 }) { return a.x + b.x; }\n");
}

#[test]
fn typed_object_pattern_param_binds_in_body() {
    assert_clean_in_ts_and_tsx(
        "export function f({ a, b }: { a: number; b: number }) { return a.x + b.x; }\n",
    );
}

#[test]
fn function_expression_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export const g = function (a, b) { return a.x + b.x; };\n");
}

#[test]
fn named_function_expression_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export const g = function h(a) { return a.x; };\n");
}

#[test]
fn catch_param_binds_in_catch_body() {
    assert_clean_in_ts_and_tsx(
        "function run() {}\nexport function f() { try { run(); } catch (e) { return e.x; } }\n",
    );
}

#[test]
fn nested_arrow_sees_outer_and_inner_params() {
    assert_clean_in_ts_and_tsx("export const g = (a) => (b) => a.x + b.x;\n");
}

#[test]
fn constructor_params_bind_in_body() {
    assert_clean_in_ts_and_tsx("export class C { constructor(a, b) { this.s = a.x + b.x; } s; }\n");
}

#[test]
fn tsx_props_bind_in_jsx_attribute_and_child_expressions() {
    let src =
        "export function A(props) { return <button onClick={props.go}>{props.label}</button>; }\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}

#[test]
fn tsx_destructured_props_bind_in_jsx() {
    let src =
        "export function A({ go, label }) { return <button onClick={go.x}>{label.x}</button>; }\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}

#[test]
fn tsx_arrow_component_param_binds_in_jsx() {
    let src = "export const A = (p) => <a href={p.url}>{p.text}</a>;\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}

#[test]
fn tsx_callback_param_binds_in_jsx_handler() {
    let src = "export function A(items) { return <ul>{items.map((i) => <li key={i.id}>{i.name}</li>)}</ul>; }\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}

#[test]
fn param_used_outside_its_function_is_still_unresolved_in_ts() {
    assert_one_unresolved(
        "m.ts",
        "function f(a) {}\nexport function g() { return a.x; }\n",
        "a",
    );
}

#[test]
fn param_used_outside_its_function_is_still_unresolved_in_tsx() {
    assert_one_unresolved(
        "m.tsx",
        "function f(a) {}\nexport function g() { return a.x; }\n",
        "a",
    );
}

#[test]
fn arrow_param_does_not_leak_into_a_sibling_function() {
    let src = "const g = (a) => a.x;\nfunction h() { return a.x; }\n";
    assert_one_unresolved("m.ts", src, "a");
}

#[test]
fn catch_param_does_not_leak_past_the_catch_body() {
    let src = "function run() {}\nfunction f() { try { run(); } catch (e) {} return e.x; }\n";
    assert_one_unresolved("m.ts", src, "e");
}
