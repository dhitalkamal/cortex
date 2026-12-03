// confidence and guard cases for `recv.name` inside macro tokens: a typed
// receiver lacking the member resolves the same as outside a macro, an untyped
// one is only possible, and numbers, tuple indexes and macro_rules bodies make
// no member use.
use cortex_core::{Engine, Symbol};

fn open(src: &str) -> Engine {
    let mut engine = Engine::new();
    engine.open("src/lib.rs", src);
    engine
}

fn defs(engine: &Engine, name: &str) -> Vec<Symbol> {
    engine
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.name == name)
        .collect()
}

fn label(d: &Symbol) -> String {
    format!("{:?}:{}", d.kind, d.container.clone().unwrap_or_default())
}

fn exact(engine: &Engine, name: &str, at: usize) -> Vec<String> {
    let mut out: Vec<String> = defs(engine, name)
        .iter()
        .filter(|d| {
            engine
                .graph()
                .usages(d)
                .iter()
                .any(|u| u.start_byte == at && u.name == name)
        })
        .map(label)
        .collect();
    out.sort();
    out
}

fn possible(engine: &Engine, name: &str, at: usize) -> Vec<String> {
    let mut out: Vec<String> = defs(engine, name)
        .iter()
        .filter(|d| {
            engine
                .graph()
                .possible_usages(d)
                .iter()
                .any(|u| u.start_byte == at && u.name == name)
        })
        .map(label)
        .collect();
    out.sort();
    out
}

fn offset_of(src: &str, needle: &str) -> usize {
    src.find(needle)
        .unwrap_or_else(|| panic!("no {needle:?} in source"))
}

#[test]
fn typed_receiver_lacking_the_member_resolves_like_outside_a_macro() {
    let src = "\
struct S;
struct T;
impl T {
    fn go(&self) {}
}
fn f(s: S) {
    let _ = s.go();
    assert!(s.go());
}
";
    let engine = open(src);
    let outside = offset_of(src, "go();\n    assert");
    let inside = offset_of(src, "go());");
    let outside_exact = exact(&engine, "go", outside);
    let outside_possible = possible(&engine, "go", outside);
    assert_eq!(outside_exact, Vec::<String>::new());
    assert_eq!(outside_possible, vec!["Method:T".to_string()]);
    assert_eq!(exact(&engine, "go", inside), outside_exact);
    assert_eq!(possible(&engine, "go", inside), outside_possible);
}

#[test]
fn blanket_trait_method_in_a_macro_resolves_like_outside_a_macro() {
    let src = "\
pub trait Ext { fn go(&self) -> bool; }
impl<T> Ext for T { fn go(&self) -> bool { true } }
struct S;
pub fn f(s: S) {
    let _ = s.go();
    assert!(s.go());
}
";
    let engine = open(src);
    let outside = offset_of(src, "go();\n    assert");
    let inside = offset_of(src, "go());");
    let outside_possible = possible(&engine, "go", outside);
    assert!(!outside_possible.is_empty(), "outside is a possible use");
    assert_eq!(possible(&engine, "go", inside), outside_possible);
    assert_eq!(exact(&engine, "go", inside), exact(&engine, "go", outside));
}

#[test]
fn untyped_receiver_call_is_only_possible_on_both_types() {
    let src = "\
struct One;
struct Two;
impl One {
    fn go(&self) {}
}
impl Two {
    fn go(&self) {}
}
fn f() {
    let x = make();
    assert!(x.go());
}
";
    let engine = open(src);
    let at = offset_of(src, "go());");
    assert_eq!(exact(&engine, "go", at), Vec::<String>::new());
    assert_eq!(
        possible(&engine, "go", at),
        vec!["Method:One", "Method:Two"]
    );
}

#[test]
fn untyped_receiver_field_read_is_only_possible_and_skips_methods() {
    let src = "\
struct One { mode: u8 }
struct Two { mode: u8 }
struct Three;
impl Three {
    fn mode(&self) -> u8 { 0 }
}
fn f() {
    let x = make();
    assert!(x.mode);
}
";
    let engine = open(src);
    let at = offset_of(src, "mode);");
    assert_eq!(exact(&engine, "mode", at), Vec::<String>::new());
    assert_eq!(
        possible(&engine, "mode", at),
        vec!["Field:One", "Field:Two"]
    );
}

#[test]
fn println_field_read_reaches_only_the_typed_receivers_field() {
    let src = "\
struct A { b: u8 }
struct C;
impl C {
    fn b(&self) -> u8 { 0 }
}
fn f(a: &A) {
    println!(\"{}\", a.b);
}
";
    let engine = open(src);
    let at = offset_of(src, "b);");
    assert_eq!(exact(&engine, "b", at), vec!["Field:A"]);
    assert_eq!(possible(&engine, "b", at), Vec::<String>::new());
}

#[test]
fn tuple_index_and_number_literals_make_no_member_use() {
    let src = "\
struct W { len: usize }
impl W {
    fn len(&self) -> usize { 0 }
    fn count(&self) -> usize { 0 }
}
fn f(t: (W, u8), x: W) {
    assert_eq!(t.0, 1);
    assert!(t.0.len() > 0);
    assert!(1.5 > 0.5);
    assert!((1..x.len).count() > 0);
    assert!(1..x.len == 1..2);
}
";
    let engine = open(src);
    // `.len()` after a tuple index and `.count()` after a `)` group have no
    // identifier receiver, so no member use is made for them: they are never
    // a possible use (the bare token still resolves by name, as any macro token)
    let after_index = offset_of(src, "len() > 0");
    assert_eq!(possible(&engine, "len", after_index), Vec::<String>::new());
    let after_group = offset_of(src, "count() > 0");
    assert_eq!(
        possible(&engine, "count", after_group),
        Vec::<String>::new()
    );
    // no reference of any kind starts on a number token or the tuple index
    for needle in ["0, 1", "0.len", "1.5", "0.5", "1..x", "1..2"] {
        let at = offset_of(src, needle);
        let hits: Vec<_> = engine
            .graph()
            .definitions()
            .iter()
            .flat_map(|d| {
                let mut us = engine.graph().usages(d);
                us.extend(engine.graph().possible_usages(d));
                us
            })
            .filter(|u| u.start_byte == at)
            .map(|u| u.name)
            .collect();
        assert_eq!(hits, Vec::<String>::new(), "use at {needle:?}");
    }
    // the real field read in `1..x.len` stays a use
    let at = offset_of(src, "len).count");
    assert_eq!(exact(&engine, "len", at), vec!["Field:W"]);
    let at2 = offset_of(src, "len == 1");
    assert_eq!(exact(&engine, "len", at2), vec!["Field:W"]);
}

#[test]
fn macro_rules_bodies_keep_their_bare_name_resolution() {
    let src = "\
struct A;
impl A {
    fn go(&self) {}
}
macro_rules! m {
    ($x:expr) => { $x.go() };
}
fn f(a: A) {
    a.go();
}
";
    let engine = open(src);
    let in_body = offset_of(src, "go() }");
    // Pre-existing template behavior, pinned on purpose: the bare name in a
    // macro_rules body is a plain ref resolved by name. No typed member use
    // is made there.
    assert_eq!(exact(&engine, "go", in_body), vec!["Method:A"]);
    let call = offset_of(src, "go();");
    assert_eq!(exact(&engine, "go", call), vec!["Method:A"]);
}
