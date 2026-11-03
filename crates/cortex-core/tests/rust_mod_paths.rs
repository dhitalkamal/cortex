// rust `#[path = "x.rs"] mod name;` puts x.rs at module `declaring::name`, not
// where its file path says. `super` and `use super::*` in it then reach the
// declaring module, like rustc.
use cortex_core::Engine;

// the diagnostic messages across all files of a whole-program load.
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
fn path_attribute_module_sees_its_declaring_parent() {
    let msgs = messages(&[
        ("src/main.rs", "mod server;\nfn main() { server::run(); }\n"),
        (
            "src/server.rs",
            "use serde_json::Value;\n\
             pub fn run() {}\n\
             fn helper(v: Value) -> Value { v }\n\
             #[cfg(test)]\n\
             #[path = \"server_tests_x.rs\"]\n\
             mod x_tests;\n",
        ),
        (
            "src/server_tests_x.rs",
            "use super::*;\n#[test]\nfn t() { let v: Value = Value::Null; helper(v); }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn path_attribute_into_a_subdirectory_resolves_super() {
    let mut engine = Engine::new();
    engine.load_files(vec![
        (
            "src/lib.rs".to_string(),
            "pub fn base() -> u8 { 1 }\n#[path = \"impls/thing.rs\"]\npub mod thing;\n".to_string(),
        ),
        (
            "src/impls/thing.rs".to_string(),
            "pub fn twice() -> u8 { super::base() * 2 }\n".to_string(),
        ),
    ]);
    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.name == "base")
        .expect("base call");
    let target = engine.graph().resolve(&call);
    assert_eq!(
        target.len(),
        1,
        "super of lib.rs::thing is the crate root: {target:?}"
    );
    assert_eq!(
        engine
            .graph()
            .definitions()
            .into_iter()
            .find(|d| d.name == "base")
            .unwrap()
            .file,
        target[0].file
    );
}
