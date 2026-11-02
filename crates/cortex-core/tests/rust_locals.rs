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
