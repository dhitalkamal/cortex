// rust path-qualified references: `crate::a::f()`, `super::f()`, `a::f()`,
// `pub use` re-exports, `Type::assoc()` and qualified type paths must resolve
// through the module tree, so find-usages, goto-definition and rename see every
// call site. external paths (`std::`, other crates) stay silent.
use cortex_core::Engine;

// find the reference to `name` in `file` and resolve it.
fn resolve_ref(engine: &Engine, file: u32, name: &str) -> Vec<cortex_core::Symbol> {
    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == file && r.name == name)
        .expect("reference not found");
    engine.graph().resolve(&call)
}

#[test]
fn crate_qualified_call_resolves_without_a_use() {
    let mut engine = Engine::new();
    let a = engine.open("src/a.rs", "pub fn helper() -> i32 { 1 }\n");
    engine.open("src/b.rs", "pub fn helper() -> i32 { 2 }\n"); // decoy
    let main = engine.open("src/main.rs", "fn run() -> i32 { crate::a::helper() }\n");

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1, "must pick src/a.rs only, not the b decoy");
    assert_eq!(target[0].file, a);
}
