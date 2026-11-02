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

#[test]
fn super_and_self_qualified_calls_resolve_through_the_module_tree() {
    let mut engine = Engine::new();
    let sub = engine.open("src/app/sub.rs", "pub fn helper() -> i32 { 1 }\n");
    engine.open("src/other.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy
                                                                   // from module ["app","sub","deep"], super is ["app","sub"]
    let deep = engine.open(
        "src/app/sub/deep.rs",
        "fn run() -> i32 { super::helper() }\n",
    );
    // from module ["app","caller"], super::sub is ["app","sub"]
    let caller = engine.open(
        "src/app/caller.rs",
        "fn run() -> i32 { super::sub::helper() }\n",
    );
    // from module ["app"], self::sub is ["app","sub"]
    let root = engine.open(
        "src/app/mod.rs",
        "pub fn run() -> i32 { self::sub::helper() }\n",
    );

    for (file, how) in [(deep, "super"), (caller, "super::sub"), (root, "self::sub")] {
        let target = resolve_ref(&engine, file, "helper");
        assert_eq!(target.len(), 1, "{how}::helper must resolve to one def");
        assert_eq!(
            target[0].file, sub,
            "{how}::helper must reach src/app/sub.rs"
        );
    }
}

#[test]
fn bare_module_path_calls_resolve_from_root_child_and_use() {
    let mut engine = Engine::new();
    let a = engine.open("src/a.rs", "pub fn helper() -> i32 { 1 }\n");
    let child = engine.open("src/app/sub.rs", "pub fn helper() -> i32 { 2 }\n");
    engine.open("src/sub.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy for the child case
                                                                 // crate root: `a::helper` is the top-level module a
    let root = engine.open("src/lib.rs", "pub fn run() -> i32 { a::helper() }\n");
    // inside module app, `sub::helper` is the child app::sub, not crate::sub
    let app = engine.open("src/app.rs", "pub fn run() -> i32 { sub::helper() }\n");
    // `use crate::a;` brings module a into scope, then `a::helper` goes through it
    let user = engine.open(
        "src/deep/user.rs",
        "use crate::a;\npub fn run() -> i32 { a::helper() }\n",
    );

    for (file, want, how) in [
        (root, a, "root a"),
        (app, child, "child sub"),
        (user, a, "use crate::a"),
    ] {
        let target = resolve_ref(&engine, file, "helper");
        assert_eq!(target.len(), 1, "{how}: one def expected, got {target:?}");
        assert_eq!(target[0].file, want, "{how}: wrong file");
    }
}

// the def named `name` in `file`.
fn def_in(engine: &Engine, file: u32, name: &str) -> cortex_core::Symbol {
    engine
        .graph()
        .definitions()
        .into_iter()
        .find(|s| s.file == file && s.name == name)
        .expect("def not found")
}

#[test]
fn find_usages_lists_every_qualified_call_site() {
    let mut engine = Engine::new();
    let a = engine.open("src/a.rs", "pub fn helper() -> i32 { 1 }\n");
    let b = engine.open("src/b.rs", "pub fn helper() -> i32 { 2 }\n"); // decoy
    let m = engine.open(
        "src/main.rs",
        "use crate::a;\nfn run() -> i32 { crate::a::helper() + a::helper() + crate::b::helper() }\n",
    );

    let usages = engine.graph().usages(&def_in(&engine, a, "helper"));
    assert_eq!(
        usages.len(),
        2,
        "crate::a::helper and a::helper, got {usages:?}"
    );
    assert!(usages.iter().all(|u| u.file == m));
    assert_eq!(
        engine.graph().usages(&def_in(&engine, b, "helper")).len(),
        1
    );
}

#[test]
fn qualified_call_follows_a_pub_use_re_export() {
    let mut engine = Engine::new();
    let scope = engine.open("src/scope.rs", "pub fn helper() -> i32 { 1 }\n");
    engine.open("src/other.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy
                                                                   // symbols re-exports helper; it has no def of its own
    engine.open("src/symbols.rs", "pub(crate) use crate::scope::helper;\n");
    let user = engine.open(
        "src/engine/mutate.rs",
        "fn run() -> i32 { crate::symbols::helper() }\n",
    );

    let target = resolve_ref(&engine, user, "helper");
    assert_eq!(target.len(), 1, "got {target:?}");
    assert_eq!(target[0].file, scope);
    assert_eq!(
        engine
            .graph()
            .usages(&def_in(&engine, scope, "helper"))
            .len(),
        1
    );
}

#[test]
fn imported_name_follows_a_pub_use_re_export() {
    let mut engine = Engine::new();
    let scope = engine.open("src/scope.rs", "pub fn helper() -> i32 { 1 }\n");
    engine.open("src/other.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy
    engine.open("src/symbols.rs", "pub use crate::scope::helper;\n");
    let user = engine.open(
        "src/engine/infer.rs",
        "use crate::symbols::helper;\nfn run() -> i32 { helper() }\n",
    );

    let target = resolve_ref(&engine, user, "helper");
    assert_eq!(target.len(), 1, "got {target:?}");
    assert_eq!(target[0].file, scope);
    assert!(
        engine.graph().diagnostics().is_empty(),
        "{:?}",
        engine.graph().diagnostics()
    );
}

#[test]
fn re_export_cycle_ends_with_no_match() {
    let mut engine = Engine::new();
    engine.open("src/a.rs", "pub use crate::b::helper;\n");
    engine.open("src/b.rs", "pub use crate::a::helper;\n");
    let q = engine.open("src/main.rs", "fn run() -> i32 { crate::a::helper() }\n");
    let i = engine.open(
        "src/user.rs",
        "use crate::b::helper;\nfn run() -> i32 { helper() }\n",
    );

    assert!(resolve_ref(&engine, q, "helper").is_empty());
    assert!(resolve_ref(&engine, i, "helper").is_empty());
}

#[test]
fn type_qualified_call_resolves_to_the_impl_method() {
    let mut engine = Engine::new();
    let cfg = engine.open(
        "src/cfg.rs",
        "pub struct Config;\nimpl Config {\n    pub fn new() -> Self { Config }\n}\n\
         pub struct Other;\nimpl Other {\n    pub fn new() -> Self { Other }\n}\n",
    );
    let main = engine.open(
        "src/main.rs",
        "use crate::cfg::Config;\nfn run() { let _ = Config::new(); let _ = crate::cfg::Config::new(); }\n",
    );

    let refs: Vec<_> = engine
        .graph()
        .references()
        .into_iter()
        .filter(|r| r.file == main && r.name == "new")
        .collect();
    assert_eq!(refs.len(), 2, "both Config::new calls are references");
    for r in &refs {
        let target = engine.graph().resolve(r);
        assert_eq!(target.len(), 1, "got {target:?}");
        assert_eq!(target[0].file, cfg);
        assert_eq!(
            target[0].container.as_deref(),
            Some("Config"),
            "not Other::new"
        );
    }
}

#[test]
fn type_qualified_call_picks_the_imported_type_among_same_named_ones() {
    let mut engine = Engine::new();
    let a = engine.open(
        "src/a.rs",
        "pub struct Config;\nimpl Config {\n    pub fn new() -> Self { Config }\n}\n",
    );
    engine.open(
        "src/b.rs",
        "pub struct Config;\nimpl Config {\n    pub fn new() -> Self { Config }\n}\n",
    );
    let main = engine.open(
        "src/main.rs",
        "use crate::a::Config;\nfn run() { let _ = Config::new(); }\n",
    );

    let target = resolve_ref(&engine, main, "new");
    assert_eq!(target.len(), 1, "got {target:?}");
    assert_eq!(target[0].file, a);
}

#[test]
fn qualified_type_path_counts_as_a_usage_of_the_struct() {
    let mut engine = Engine::new();
    let types = engine.open("src/types.rs", "pub struct Symbol;\n");
    engine.open("src/other.rs", "pub struct Symbol;\n"); // decoy
    let user = engine.open(
        "src/graph.rs",
        "pub fn first(s: crate::types::Symbol) -> Option<crate::types::Symbol> { Some(s) }\n",
    );

    let target = resolve_ref(&engine, user, "Symbol");
    assert_eq!(target.len(), 1, "got {target:?}");
    assert_eq!(target[0].file, types);
    assert_eq!(
        engine
            .graph()
            .usages(&def_in(&engine, types, "Symbol"))
            .len(),
        2
    );
}

#[test]
fn external_crate_paths_raise_no_unresolved_diagnostics() {
    let mut engine = Engine::new();
    engine.open(
        "src/main.rs",
        "pub fn run() -> usize {\n\
         \x20   let text = std::fs::read_to_string(\"x\").unwrap_or_default();\n\
         \x20   let json = serde_json::to_string(&1).unwrap();\n\
         \x20   let map: std::collections::HashMap<u8, u8> = std::collections::HashMap::new();\n\
         \x20   text.len() + json.len() + map.len()\n\
         }\n",
    );
    let diags = engine.graph().diagnostics();
    assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
}

#[test]
fn missing_project_module_path_stays_silent() {
    let mut engine = Engine::new();
    let main = engine.open("src/main.rs", "fn run() -> i32 { crate::missing::f() }\n");

    assert!(resolve_ref(&engine, main, "f").is_empty());
    assert!(
        engine.graph().diagnostics().is_empty(),
        "{:?}",
        engine.graph().diagnostics()
    );
}

#[test]
fn rename_rewrites_qualified_and_re_exported_call_sites() {
    let mut engine = Engine::new();
    let scope = engine.open("src/scope.rs", "pub fn helper() -> i32 { 1 }\n");
    let other = engine.open("src/other.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy
    let symbols = engine.open("src/symbols.rs", "pub(crate) use crate::scope::helper;\n");
    let user = engine.open(
        "src/user.rs",
        "fn run() -> i32 { crate::scope::helper() + crate::symbols::helper() + crate::other::helper() }\n",
    );

    let def = def_in(&engine, scope, "helper");
    engine.apply(cortex_core::Intent::Rename {
        file: scope,
        byte: def.start_byte,
        to: "assist".into(),
    });

    assert!(engine.text(scope).contains("fn assist"));
    assert!(engine.text(symbols).contains("use crate::scope::assist"));
    assert!(
        engine
            .text(user)
            .contains("crate::scope::assist() + crate::symbols::assist() + crate::other::helper()"),
        "{}",
        engine.text(user)
    );
    assert!(engine.text(other).contains("fn helper"), "decoy untouched");
}
