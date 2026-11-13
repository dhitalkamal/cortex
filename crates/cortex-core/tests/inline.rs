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
    assert!(out.contains("return compute();"), "use inlined: {out}");
}

#[test]
fn python_inlines_an_assignment() {
    let src = "def f():\n    z = make()\n    return z\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);

    inline_at(&mut engine, file, src, "z = make()");
    let out = engine.text(file);

    assert!(!out.contains("z = make()"), "declaration removed: {out}");
    assert!(out.contains("return make()"), "use inlined: {out}");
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

// the cursor may sit on a use of the variable, not only on its declaration
fn inline_at_last(engine: &mut Engine, file: u32, src: &str, needle: &str) {
    let byte = src.rfind(needle).unwrap();
    engine.apply(Intent::InlineVariable { file, byte });
}

#[test]
fn rust_inlines_from_a_use_of_the_variable() {
    let src = "fn f(x: i32) -> i32 {\n    let y = x + 1;\n    y * 2\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);
    inline_at_last(&mut engine, file, src, "y * 2");
    let out = engine.text(file);
    assert!(
        !out.contains("let y"),
        "declaration should be removed: {out}"
    );
    assert!(out.contains("(x + 1) * 2"), "use inlined: {out}");
}

#[test]
fn python_inlines_from_a_use_of_the_variable() {
    let src = "def f(a):\n    total = a * 3\n    return total\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);
    inline_at_last(&mut engine, file, src, "total");
    let out = engine.text(file);
    assert!(
        !out.contains("total ="),
        "assignment should be removed: {out}"
    );
    assert!(out.contains("return (a * 3)"), "use inlined: {out}");
}

#[test]
fn inline_from_a_use_picks_the_binding_in_scope() {
    // two functions bind `v`; the cursor is on the second one's use
    let src =
        "fn a() -> i32 {\n    let v = 1;\n    v\n}\nfn b() -> i32 {\n    let v = 2;\n    v\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);
    inline_at_last(&mut engine, file, src, "v\n}");
    let out = engine.text(file);
    assert!(
        out.contains("let v = 1;\n    v\n"),
        "first fn untouched: {out}"
    );
    assert!(
        out.contains("    2\n") && !out.contains("let v = 2"),
        "second fn inlined: {out}"
    );
}

// a primary expression (call, method call, field, literal, path) binds tighter
// than anything around it, so it goes in bare; warden's `category` inlined to
// `base.join((category_of_ext(ext)))`, which rustc flags as unused_parens
#[test]
fn a_call_is_inlined_without_parentheses() {
    let src = "fn category_of_ext(e: &str) -> &str { e }\nfn f(base: &str, ext: &str) -> String {\n    let category = category_of_ext(ext);\n    format!(\"{}{}\", base, category.len())\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("src/lib.rs", src);
    let at = src.find("category =").unwrap();
    engine.apply(Intent::InlineVariable { file, byte: at });
    let out = engine.text(file);
    assert!(out.contains("category_of_ext(ext).len()"), "{out}");
    assert!(!out.contains("(category_of_ext(ext))"), "{out}");
}

// a binary value still needs them where precedence could change the meaning
#[test]
fn a_binary_value_keeps_its_parentheses_under_a_method_call() {
    let src = "fn f(a: i32, b: i32) -> i32 {\n    let s = a + b;\n    s.pow(2)\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("src/lib.rs", src);
    engine.apply(Intent::InlineVariable {
        file,
        byte: src.find("s =").unwrap(),
    });
    assert!(
        engine.text(file).contains("(a + b).pow(2)"),
        "{}",
        engine.text(file)
    );
}
