// inline-variable refactor over the intent path: replace a local variable's
// in-scope uses with its initializer and delete the declaration. deliberately
// conservative - it no-ops rather than risk a wrong edit when the variable is
// shadowed, reassigned, or not a simple local binding.
use cortex_core::{Engine, Intent};

// apply an inline at the first occurrence of `needle` in the source.
fn inline_at(engine: &mut Engine, file: u32, src: &str, needle: &str) {
    let byte = src.find(needle).unwrap();
    engine.apply(Intent::InlineVariable { file, byte });
}

#[test]
fn rust_inlines_a_local_and_removes_the_declaration() {
    let src = "fn f() -> i32 {\n    let x = 1 + 2;\n    x + x\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);

    inline_at(&mut engine, file, src, "let x");
    let out = engine.text(file);

    // the declaration is gone and both uses became the parenthesized initializer.
    assert!(
        !out.contains("let x"),
        "declaration should be removed: {out}"
    );
    assert_eq!(
        out.matches("(1 + 2)").count(),
        2,
        "both uses inlined: {out}"
    );
    assert!(!out.contains(" x "), "no bare `x` should remain: {out}");
}

#[test]
fn ts_inlines_a_const() {
    let src = "function f() {\n    const y = compute();\n    return y;\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.ts", src);

    inline_at(&mut engine, file, src, "const y");
    let out = engine.text(file);

    assert!(!out.contains("const y"), "declaration removed: {out}");
    assert!(out.contains("return (compute());"), "use inlined: {out}");
}

#[test]
fn python_inlines_an_assignment() {
    let src = "def f():\n    z = make()\n    return z\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);

    inline_at(&mut engine, file, src, "z = make()");
    let out = engine.text(file);

    assert!(!out.contains("z = make()"), "declaration removed: {out}");
    assert!(out.contains("return (make())"), "use inlined: {out}");
}

#[test]
fn inline_is_a_noop_when_the_variable_is_reassigned() {
    // `x` is written again after its declaration, so the initializer is not its
    // value everywhere; inlining must not fire.
    let src = "fn f() -> i32 {\n    let mut x = 1;\n    x = 2;\n    x\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);

    inline_at(&mut engine, file, src, "let mut x");
    let out = engine.text(file);
    assert!(out.contains("let mut x = 1"), "should be a no-op: {out}");
}

#[test]
fn inline_is_a_noop_when_the_name_is_shadowed() {
    // an inner block redeclares `x`; inlining the outer one is unsafe, so no-op.
    let src = "fn f() -> i32 {\n    let x = 1;\n    { let x = 2; let _ = x; }\n    x\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);

    inline_at(&mut engine, file, src, "let x = 1");
    let out = engine.text(file);

    // unchanged: the outer declaration is still present.
    assert!(out.contains("let x = 1"), "should be a no-op: {out}");
}
