// `infer X` binds in the true branch of its conditional type and inside the
// extends type itself, wherever it nests in that extends type.
use cortex_core::Engine;

fn diags(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("a.ts", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn unresolved(src: &str, name: &str) -> bool {
    let pat = format!("`{name}`");
    diags(src).iter().any(|m| m.contains(&pat))
}

#[test]
fn infer_in_method_signature_binds_true_branch() {
    let src = "export type P<T> = T extends { toJSON(): infer J } ? J : never;\n";
    assert!(!unresolved(src, "J"), "{:?}", diags(src));
}

#[test]
fn infer_in_method_signature_used_in_nested_conditional() {
    let src = "export type P<T, E> = T extends {\n  toJSON(): infer J\n}\n  ? (() => J) extends () => string ? J : P<J, E>\n  : never;\n";
    assert!(!unresolved(src, "J"), "{:?}", diags(src));
}

#[test]
fn infer_in_function_type_param_and_return() {
    let src = "export type A<T> = T extends (a: infer X) => infer Y ? [X, Y] : never;\n";
    assert!(diags(src).is_empty(), "{:?}", diags(src));
}

#[test]
fn infer_in_property_signature_function() {
    let src = "export type A<T> = T extends { f: (x: infer X) => void } ? X : never;\n";
    assert!(!unresolved(src, "X"), "{:?}", diags(src));
}

#[test]
fn infer_in_tuple_and_template_and_generic() {
    let src = "export type A<T> = T extends [infer H, ...infer R] ? [H, R] : never;\n\
export type B<T> = T extends `${infer L}-${infer R}` ? [L, R] : never;\n\
export type C<T> = T extends Array<{ k: Promise<infer V> }> ? V : never;\n";
    assert!(diags(src).is_empty(), "{:?}", diags(src));
}

#[test]
fn infer_used_later_in_extends_type() {
    let src = "export type A<T> = T extends { a(): infer X; b: Array<X> } ? 1 : 0;\n";
    assert!(!unresolved(src, "X"), "{:?}", diags(src));
}

#[test]
fn infer_with_constraint_binds_name_only() {
    let src = "export type Foo = string;\nexport type A<T> = T extends { f(): infer X extends Foo } ? X : never;\n";
    assert!(diags(src).is_empty(), "{:?}", diags(src));
}

#[test]
fn infer_unresolved_in_false_branch() {
    let src = "export type P<T> = T extends { toJSON(): infer J } ? 1 : J;\n";
    assert!(unresolved(src, "J"), "{:?}", diags(src));
}

#[test]
fn infer_unresolved_outside_conditional() {
    let src = "export type P<T> = T extends { toJSON(): infer J } ? 1 : 2;\nexport type Q = J;\n";
    assert!(unresolved(src, "J"), "{:?}", diags(src));
}

#[test]
fn sibling_conditionals_do_not_share_infer() {
    let src =
        "export type P<T> = T extends { a(): infer J } ? J : T extends { b(): infer K } ? K : J;\n";
    assert!(unresolved(src, "J"), "{:?}", diags(src));
    assert!(!unresolved(src, "K"), "{:?}", diags(src));
}
