// rust local names: let bindings (closures included), fn and closure params,
// and match / if let / for patterns are bindings scoped to their block or
// construct, so calling one resolves instead of being reported unresolved.
use cortex_core::Engine;

// the diagnostic messages for one file's source.
fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("src/main.rs", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn let_bound_closure_call_resolves() {
    let msgs = messages(
        "pub fn run() -> usize {\n    let text = |n: usize| n + 1;\n    let mut pick = |n: usize| n * 2;\n    text(2) + pick(3)\n}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn params_and_pattern_bindings_resolve_when_called() {
    let msgs = messages(
        "pub fn apply(f: fn(u8) -> u8, (g, mut h): (fn() -> u8, fn() -> u8)) -> u8 {\n\
         \x20   let run = |k: fn() -> u8, (m, _n): (fn() -> u8, u8)| k() + m();\n\
         \x20   let pick = match Some(g) { Some(p) => p(), None => 0 };\n\
         \x20   let first = if let Some(q) = Some(h) { q() } else { 0 };\n\
         \x20   let mut sum = 0;\n\
         \x20   for (cb, _) in [(g, 1u8)] { sum += cb(); }\n\
         \x20   h = g;\n\
         \x20   f(1) + run(g, (h, 0)) + pick + first + sum\n\
         }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn locals_do_not_leak_and_guards_do_not_bind() {
    let msgs = messages(
        "pub fn a() -> u8 { let t = || 1; t() }\n\
         pub fn b() -> u8 { t() }\n\
         pub fn c(o: Option<u8>) -> u8 { match o { Some(v) if ready(v) => v, _ => 0 } }\n",
    );
    assert_eq!(
        msgs,
        vec![
            "unresolved reference `t`".to_string(),
            "unresolved reference `ready`".to_string()
        ],
        "b's t and the guard's ready are real errors"
    );
}

#[test]
fn let_shadowing_its_own_initializer_calls_the_outer_fn() {
    let mut engine = Engine::new();
    let file = engine.open(
        "src/main.rs",
        "fn root() -> u8 { 1 }\npub fn a() -> u8 {\n    let root = root();\n    root\n}\n",
    );
    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == file && r.name == "root")
        .unwrap();
    let target = engine.graph().resolve(&call);
    assert_eq!(target.len(), 1, "got {target:?}");
    assert_eq!(
        target[0].kind,
        cortex_core::SymbolKind::Function,
        "the fn, not the let"
    );
    let msgs: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
