mod common;
use common::{def_at, A_RS, B_RS, M_PY};
use cortex_core::{Engine, Intent};

#[test]
fn rename_is_scope_and_language_aware() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", A_RS);
    let b = engine.open("b.rs", B_RS);
    let m = engine.open("m.py", M_PY);

    let byte = def_at(&engine, a, "helper");
    let report = engine.apply(Intent::Rename {
        file: a,
        byte,
        to: "assist".into(),
    });

    assert_eq!(report.occurrences, 5); // 1 def + 3 rust refs + 1 import
    assert!(engine.text(a).contains("fn assist"));
    assert!(engine.text(b).contains("assist(10) + assist(20)"));
    // The import in b.rs is rewritten too — no dangling `use`.
    assert!(engine.text(b).contains("use crate::assist"));
    // Python helper is a different symbol; it must be untouched.
    assert!(engine.text(m).contains("def helper"));
    assert!(engine.text(m).contains("return helper(41)"));
}

#[test]
fn extract_infers_typed_parameters() {
    let src = "struct Config {}\n\
impl Config {\n    fn level(&self) -> i32 { 0 }\n}\n\
fn f(c: Config) -> i32 { c.level() }\n";
    let mut engine = Engine::new();
    let file = engine.open("e.rs", src);

    let a = src.rfind("c.level()").unwrap();
    let b = a + "c.level()".len();
    engine.apply(Intent::Extract {
        file,
        start: a,
        end: b,
        name: "go".into(),
    });

    let text = engine.text(file);
    // `c` is a free variable of type Config -> it becomes a typed parameter.
    assert!(text.contains("fn go(c: Config)"), "{text}");
    assert!(text.contains("go(c)"), "{text}");
}

#[test]
fn extract_infers_return_type() {
    let src = "struct Config {}\nstruct Widget {}\n\
impl Config {\n    fn build(&self) -> Widget { Widget {} }\n}\n\
fn f(c: Config) -> Widget { c.build() }\n";
    let mut engine = Engine::new();
    let file = engine.open("e.rs", src);

    let a = src.rfind("c.build()").unwrap();
    let b = a + "c.build()".len();
    engine.apply(Intent::Extract {
        file,
        start: a,
        end: b,
        name: "go".into(),
    });

    let text = engine.text(file);
    // The extracted expression's type (Widget) becomes the return type.
    assert!(text.contains("fn go(c: Config) -> Widget"), "{text}");
}

#[test]
fn extract_function_creates_a_function_and_a_call() {
    let src = "fn helper(x: i32) -> i32 { x }\nfn main() -> i32 { helper(10) + helper(20) }\n";
    let mut engine = Engine::new();
    let f = engine.open("e.rs", src);

    let a = src.find("helper(10)").unwrap();
    let b = a + "helper(10) + helper(20)".len();
    engine.apply(Intent::Extract {
        file: f,
        start: a,
        end: b,
        name: "extracted".into(),
    });

    let text = engine.text(f);
    assert!(text.contains("fn extracted()"));
    // The new function is indexed, and the call site resolves to it.
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "extracted")
        .unwrap();
    assert_eq!(engine.graph().usages(&def).len(), 1);
}

#[test]
fn extract_with_non_char_boundary_offsets_does_not_panic() {
    // "fn f(){ aé }" - é is a 2-byte UTF-8 char occupying bytes 9-10.
    // start=8 lands on 'a' (a valid boundary) but end=10 lands mid-é
    // (not a valid boundary). Slicing this range used to panic and take
    // the whole server process down with it.
    let src = "fn f(){ aé }";
    let mut engine = Engine::new();
    let file = engine.open("e.rs", src);

    let report = engine.apply(Intent::Extract {
        file,
        start: 8,
        end: 10,
        name: "go".into(),
    });

    // Invalid offsets are rejected, not applied - same as other
    // out-of-range extract requests (see start >= end handling above).
    assert_eq!(report.occurrences, 0);
    assert_eq!(engine.text(file), src, "source must be left untouched");
}
