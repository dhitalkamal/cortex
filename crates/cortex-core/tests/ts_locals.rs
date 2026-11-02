// const/let/var declarations, destructuring patterns, loop variables and
// constructor parameter properties bind in their scope, so using them never
// reports an unresolved reference. block-scoped names stay in their block and
// function-scoped names stay in their function. uses are written as `name.x`
// or `name()` because the engine only reports a base, call target or jsx tag.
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

// the same leak must be reported as plain ts and as tsx
fn assert_one_unresolved_in_ts_and_tsx(src: &str, name: &str) {
    for path in ["m.ts", "m.tsx"] {
        assert_one_unresolved(path, src, name);
    }
}

#[test]
fn const_declaration_binds_in_scope() {
    assert_clean_in_ts_and_tsx("export function f() { const x = 1; return x.y; }\n");
}

#[test]
fn let_declaration_assigned_later_binds_in_scope() {
    assert_clean_in_ts_and_tsx("export function f() { let y; y = 2; return y.x; }\n");
}

#[test]
fn var_declaration_without_init_binds_in_scope() {
    assert_clean_in_ts_and_tsx("export function f() { var z; return z.x; }\n");
}

#[test]
fn top_level_const_binds_in_later_functions() {
    assert_clean_in_ts_and_tsx("const x = {};\nexport function f() { return x.y; }\n");
}

#[test]
fn object_destructuring_binds_each_name() {
    assert_clean_in_ts_and_tsx(
        "function useQuery() { return {}; }\nexport function f() { const { data, error } = useQuery(); return data.x + error.x; }\n",
    );
}

#[test]
fn array_destructuring_binds_each_name() {
    assert_clean_in_ts_and_tsx(
        "export function f(arr) { const [a, b] = arr; return a.x + b.x; }\n",
    );
}

#[test]
fn nested_object_destructuring_binds_the_inner_name() {
    assert_clean_in_ts_and_tsx("export function f(o) { const { a: { b } } = o; return b.x; }\n");
}

#[test]
fn object_pattern_with_array_inside_binds_the_element() {
    assert_clean_in_ts_and_tsx("export function f(o) { const { a: [c] } = o; return c.x; }\n");
}

#[test]
fn renamed_destructuring_binds_the_new_name() {
    assert_clean_in_ts_and_tsx("export function f(o) { const { a: b } = o; return b.x; }\n");
}

#[test]
fn renamed_destructuring_does_not_bind_the_old_name() {
    assert_one_unresolved_in_ts_and_tsx(
        "export function f(o) { const { a: b } = o; return a.x; }\n",
        "a",
    );
}

#[test]
fn object_destructuring_defaults_bind_in_scope() {
    assert_clean_in_ts_and_tsx("export function f(o) { const { a = 1 } = o; return a.x; }\n");
}

#[test]
fn array_destructuring_defaults_bind_in_scope() {
    assert_clean_in_ts_and_tsx("export function f(o) { const [a = 1] = o; return a.x; }\n");
}

#[test]
fn object_rest_binds_in_scope() {
    assert_clean_in_ts_and_tsx(
        "export function f(o) { const { a, ...rest } = o; return a.x + rest.x; }\n",
    );
}

#[test]
fn array_rest_binds_in_scope() {
    assert_clean_in_ts_and_tsx(
        "export function f(o) { const [first, ...others] = o; return first.x + others.x; }\n",
    );
}

#[test]
fn typed_const_binds_in_scope() {
    assert_clean_in_ts_and_tsx(
        "interface Foo { y: number }\nexport function f(v) { const x: Foo = v; return x.y; }\n",
    );
}

#[test]
fn arrow_valued_const_is_callable() {
    assert_clean_in_ts_and_tsx("export function g() { const f = () => 1; return f(); }\n");
}

#[test]
fn for_of_const_variable_binds_in_the_loop() {
    assert_clean_in_ts_and_tsx(
        "export function f(items) { for (const item of items) { item.x; } }\n",
    );
}

#[test]
fn for_of_destructured_entries_bind_in_the_loop() {
    assert_clean_in_ts_and_tsx(
        "export function f(o) { for (const [k, v] of Object.entries(o)) { k.x; v.x; } }\n",
    );
}

#[test]
fn for_in_variable_binds_in_the_loop() {
    assert_clean_in_ts_and_tsx("export function f(o) { for (const k in o) { k.x; } }\n");
}

#[test]
fn plain_for_let_counter_binds_in_the_loop() {
    assert_clean_in_ts_and_tsx("export function f() { for (let i = 0; i < 3; i++) { i.x; } }\n");
}

#[test]
fn nested_object_pattern_param_binds_the_inner_name() {
    assert_clean_in_ts_and_tsx("export const g = ({ a: { b } }) => b.x;\n");
}

#[test]
fn array_pattern_param_defaults_and_rest_bind() {
    assert_clean_in_ts_and_tsx("export const g = ([a = 1, ...r]) => a.x + r.x;\n");
}

#[test]
fn optional_param_with_pattern_type_binds() {
    assert_clean_in_ts_and_tsx(
        "export function f({ a }: { a: number } = { a: 1 }, [b]: number[] = []) { return a.x + b.x; }\n",
    );
}

#[test]
fn constructor_parameter_property_binds_in_body() {
    assert_clean_in_ts_and_tsx(
        "interface Svc { go(): void }\nexport class C { constructor(private svc: Svc) { svc.go(); } }\n",
    );
}

#[test]
fn constructor_readonly_parameter_property_binds_in_body() {
    assert_clean_in_ts_and_tsx(
        "interface Svc { go(): void }\nexport class C { constructor(public readonly svc: Svc, private n = 1) { svc.go(); n.x; } }\n",
    );
}

#[test]
fn block_scoped_const_is_unresolved_after_its_block() {
    assert_one_unresolved_in_ts_and_tsx(
        "export function f(c) { if (c) { const t = 1; } return t.x; }\n",
        "t",
    );
}

#[test]
fn block_scoped_let_is_unresolved_after_its_block() {
    assert_one_unresolved_in_ts_and_tsx(
        "export function f(c) { if (c) { let t = 1; } return t.x; }\n",
        "t",
    );
}

#[test]
fn for_loop_variable_is_unresolved_after_the_loop() {
    assert_one_unresolved_in_ts_and_tsx(
        "export function f(items) { for (const item of items) {} return item.x; }\n",
        "item",
    );
}

#[test]
fn local_does_not_leak_into_a_sibling_function() {
    assert_one_unresolved_in_ts_and_tsx(
        "function a() { const x = {}; return x.y; }\nfunction b() { return x.y; }\n",
        "x",
    );
}

#[test]
fn var_does_not_leak_into_a_sibling_function() {
    assert_one_unresolved_in_ts_and_tsx(
        "function a() { var z = {}; return z.y; }\nfunction b() { return z.y; }\n",
        "z",
    );
}

#[test]
fn tsx_use_state_pair_binds_in_component_and_handler() {
    let src = "import { useState } from 'react';\nexport function A() { const [open, setOpen] = useState(false); return <div onClick={() => setOpen(!open)}>{open.x}</div>; }\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}

#[test]
fn tsx_local_const_binds_in_jsx_tag_and_expression() {
    let src = "export function A(p) { const Tag = p.tag; const label = p.label; return <Tag>{label.x}</Tag>; }\n";
    assert_eq!(messages_in("m.tsx", src), Vec::<String>::new());
}
