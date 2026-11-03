// variance annotations (`in`, `out`) on type parameters. the typescript
// grammar cannot parse them and recovers with error nodes, so the modifier
// must not count as a reference and the parameter must still bind.
use cortex_core::Engine;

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

fn assert_clean(src: &str) {
    for path in ["m.ts", "m.tsx"] {
        assert_eq!(
            messages_in(path, src),
            Vec::<String>::new(),
            "{path}: {src}"
        );
    }
}

#[test]
fn out_with_defaults_on_interface() {
    assert_clean(
        "export interface Z<out Output = unknown, in Input = unknown> { o: Output; i: Input; }\n",
    );
}

#[test]
fn out_with_constraint_after_a_comment() {
    assert_clean(
        "interface E { a: string }\n\
         export interface Z<\n  /** cast */\n  out T extends E = E,\n> { v: T; }\n",
    );
}

#[test]
fn param_named_like_the_modifier_target() {
    assert_clean(
        "export interface I<out O = unknown, out I2 = unknown> { output: O; input: I2; }\n",
    );
    assert_clean("export interface J<out O = unknown> { output: O; }\n");
}

#[test]
fn bare_out_and_in_out() {
    assert_clean("export interface Q<out T> { v: T; }\n");
    assert_clean("export interface P<in out X> { v: X; set(x: X): void; }\n");
}

#[test]
fn on_classes_and_aliases() {
    assert_clean("export class C<out T> { v!: T; }\nexport type A<in T> = (x: T) => void;\n");
}

#[test]
fn unknown_type_is_still_reported() {
    let got = messages_in("m.ts", "export interface Q<out T> { v: T; w: Nope; }\n");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("Nope"), "{got:?}");
}
