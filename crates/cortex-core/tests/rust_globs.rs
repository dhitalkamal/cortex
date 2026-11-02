// rust glob imports: `use super::*` / `use crate::m::*` of a project module
// bring in that module's items and its own imports. a glob of something
// outside the project brings in nothing cortex can see, so names stay flagged.
use cortex_core::Engine;

// the diagnostic messages across all files.
fn messages(engine: &Engine) -> Vec<String> {
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn super_glob_reaches_the_parent_module_items() {
    let mut engine = Engine::new();
    let foo = engine.open(
        "src/foo.rs",
        "pub fn helper() -> u8 { 1 }\nfn private() -> u8 { 2 }\n",
    );
    engine.open("src/helper.rs", "pub fn helper() -> u8 { 9 }\n"); // decoy
    let tests = engine.open(
        "src/foo/tests.rs",
        "use super::*;\nfn check() -> u8 { helper() + private() }\n",
    );

    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == tests && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    assert_eq!(target.len(), 1, "got {target:?}");
    assert_eq!(target[0].file, foo);
    let msgs = messages(&engine);
    assert!(msgs.iter().all(|m| !m.contains("unresolved")), "{msgs:?}");
}

#[test]
fn super_glob_brings_the_parent_imports_too() {
    let mut engine = Engine::new();
    engine.open(
        "src/server.rs",
        "use serde_json::Value;\npub fn make() -> Value { Value::Null }\n",
    );
    engine.open(
        "src/server/tests.rs",
        "use super::*;\nfn check(v: Value) -> Value { make(); v }\n",
    );
    let msgs = messages(&engine);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn external_glob_names_stay_reported() {
    let mut engine = Engine::new();
    engine.open(
        "src/main.rs",
        "use rayon::prelude::*;\npub fn run() -> usize { par_sum() }\n",
    );
    assert_eq!(
        messages(&engine),
        vec!["unresolved reference `par_sum`".to_string()]
    );
}
