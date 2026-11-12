// a rust trait import that only provides methods (`use bytes::BufExt;` for
// `x.get_u8()`) is never named, so it cannot be proven unused without types.
// type and function imports that go unused are still reported.
use cortex_core::Engine;

fn messages(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn ext_suffix_trait_import_is_not_unused() {
    let msgs = messages(&[(
        "src/main.rs",
        "use tower::ServiceExt;\nuse tokio_stream::StreamExt;\nfn main() { let _ = 1; }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn external_import_never_named_anywhere_may_be_a_method_trait() {
    let msgs = messages(&[
        ("src/main.rs", "mod a;\nfn main() { a::f(); }\n"),
        (
            "src/a.rs",
            "use serde::ser::SerializeStruct;\npub fn f() { let _ = 1; }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn project_trait_import_is_not_unused() {
    let msgs = messages(&[
        (
            "src/main.rs",
            "mod a;\nmod b;\nfn main() { a::f(); b::g(); }\n",
        ),
        (
            "src/a.rs",
            "pub trait Sink { fn put(&self); }\npub fn f() {}\n",
        ),
        (
            "src/b.rs",
            "use crate::a::Sink;\npub fn g() { let _ = 1; }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unused_type_import_named_elsewhere_is_reported() {
    let msgs = messages(&[
        (
            "src/main.rs",
            "mod a;\nmod b;\nfn main() { a::f(); b::g(); }\n",
        ),
        (
            "src/a.rs",
            "use serde_json::Value;\npub fn f(_v: Value) {}\n",
        ),
        ("src/b.rs", "use serde_json::Value;\npub fn g() {}\n"),
    ]);
    assert_eq!(msgs, vec!["unused import `Value`".to_string()]);
}

#[test]
fn unused_function_import_is_reported() {
    let msgs = messages(&[("src/main.rs", "use std::mem::swap;\nfn main() {}\n")]);
    assert_eq!(msgs, vec!["unused import `swap`".to_string()]);
}

#[test]
fn same_name_from_another_module_does_not_make_it_a_type() {
    let msgs = messages(&[
        (
            "src/main.rs",
            "mod a;\nmod b;\nfn main() { a::f(todo!()); b::g(); }\n",
        ),
        (
            "src/a.rs",
            "use std::task::Context;\npub fn f(_c: &mut Context) {}\n",
        ),
        (
            "src/b.rs",
            "use anyhow::Context;\npub fn g() { let _ = 1; }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
