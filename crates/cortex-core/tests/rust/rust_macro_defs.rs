// a name a project module exports but defines through macro_rules (axum's
// `get`) is not an unresolved reference where it is imported and used.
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
fn macro_generated_fn_reexported_and_imported_resolves() {
    let msgs = messages(&[
        ("src/lib.rs", "pub mod routing;\npub mod user;\n"),
        (
            "src/routing/mod.rs",
            "pub mod method;\npub use self::method::{get, post};\n",
        ),
        (
            "src/routing/method.rs",
            "macro_rules! mk { ($n:ident) => { pub fn $n() {} }; }\nmk!(get);\nmk!(post);\n",
        ),
        (
            "src/user.rs",
            "use crate::routing::get;\npub fn run() { get(); }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn missing_item_without_macros_stays_unresolved() {
    let msgs = messages(&[
        ("src/lib.rs", "pub mod routing;\npub mod user;\n"),
        ("src/routing.rs", "pub fn other() {}\n"),
        (
            "src/user.rs",
            "use crate::routing::get;\npub fn run() { get(); }\n",
        ),
    ]);
    assert!(
        msgs.iter()
            .any(|m| m.contains("unresolved reference `get`")),
        "{msgs:?}"
    );
}
