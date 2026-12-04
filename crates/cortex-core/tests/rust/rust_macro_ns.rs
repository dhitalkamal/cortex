// rust keeps macros in their own namespace: `use serde_json::json;` used only
// as `json!(..)` does not clash with a value named `json`. a std module that
// shares a primitive's name (`use std::str;`) is not reported unused either.
use cortex_core::Engine;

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
fn macro_only_import_does_not_clash_with_a_fn() {
    let msgs = messages(
        "use serde_json::json;\nasync fn json() -> u8 { 1 }\npub fn f() { let _ = json!([1]); }\n",
    );
    assert!(!msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}

#[test]
fn value_import_still_clashes_with_a_fn() {
    let msgs = messages("use a::json;\nfn json() {}\npub fn f() { json(); }\n");
    assert!(msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}

#[test]
fn macro_import_clashes_with_nothing_even_when_the_value_is_called() {
    let msgs = messages("use a::json;\nfn json() {}\npub fn f() { json!(1); json(); }\n");
    assert!(!msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}

#[test]
fn primitive_named_module_import_is_not_unused() {
    let msgs = messages("use std::str;\npub fn f(_s: &str) {}\n");
    assert!(msgs.is_empty(), "{msgs:?}");
}
