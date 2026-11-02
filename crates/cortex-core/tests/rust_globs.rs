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
    let foo = engine.open("src/foo.rs", "pub fn helper() -> u8 { 1 }\nfn private() -> u8 { 2 }\n");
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
