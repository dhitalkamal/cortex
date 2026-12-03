// ruby calls that may reach methods outside the project are not unresolved:
// a call on a receiver (`OS.mac?`) and a bare call inside a subclass (a DSL
// such as `url "..."` inherited from a framework base class).
use cortex_core::Engine;

fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("f.rb", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn receiver_call_is_not_unresolved() {
    assert!(messages("def run\n  OS.mac?\nend\n").is_empty());
}

#[test]
fn subclass_dsl_calls_are_not_unresolved() {
    let msgs =
        messages("class Pkg < Formula\n  version '1'\n  url \"x\"\n  conflicts_with \"y\"\nend\n");
    assert!(msgs.is_empty(), "{msgs:?}");
}

#[test]
fn plain_unknown_call_is_still_reported() {
    let msgs = messages("def run\n  missing()\nend\n");
    assert!(msgs.iter().any(|m| m.contains("missing")), "{msgs:?}");
}
