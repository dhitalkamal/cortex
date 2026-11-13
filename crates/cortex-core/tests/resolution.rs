mod common;
use common::{def_at, A_RS, B_RS, M_PY};
use cortex_core::{Engine, SymbolKind};

const T_TS: &str =
    "function helper(x) { return x + 1; }\nfunction run() { return helper(1) + helper(2); }\n";

const NESTED_RS: &str = "fn helper() -> i32 { 0 }\n\
fn main() -> i32 {\n    fn helper() -> i32 { 1 }\n    helper()\n}\n\
fn other() -> i32 { helper() }\n";

#[test]
fn resolution_is_language_scoped() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", A_RS);
    engine.open("b.rs", B_RS);
    let m = engine.open("m.py", M_PY);

    let rust = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == a)
        .unwrap();
    let py = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == m && d.name == "helper")
        .unwrap();

    // Rust helper: 1 call in a.rs + 2 in b.rs. Python helper: 1 call in m.py.
    assert_eq!(engine.graph().usages(&rust).len(), 3);
    assert_eq!(engine.graph().usages(&py).len(), 1);
}

#[test]
fn resolution_isolates_all_three_languages() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", A_RS);
    engine.open("b.rs", B_RS);
    let m = engine.open("m.py", M_PY);
    let t = engine.open("t.ts", T_TS);

    let rust = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == a)
        .unwrap();
    let py = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == m && d.name == "helper")
        .unwrap();
    let ts = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == t && d.name == "helper")
        .unwrap();

    assert_eq!(engine.graph().usages(&rust).len(), 3);
    assert_eq!(engine.graph().usages(&py).len(), 1);
    assert_eq!(engine.graph().usages(&ts).len(), 2);
}

#[test]
fn cross_file_resolves_within_language() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", A_RS);
    let b = engine.open("b.rs", B_RS);
    engine.open("m.py", M_PY);

    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == b && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, a);
}

#[test]
fn cross_file_resolution_requires_an_import() {
    let mut engine = Engine::new();
    engine.open("a.rs", "fn helper() -> i32 { 0 }\n");
    // b.rs calls helper WITHOUT importing it -> unresolved.
    engine.open("b.rs", "fn compute() -> i32 { helper() }\n");
    assert!(engine
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("unresolved") && d.message.contains("helper")));

    // c.rs imports helper -> resolves to a.rs, no diagnostic.
    let c = engine.open(
        "c.rs",
        "use crate::helper;\nfn other() -> i32 { helper() }\n",
    );
    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == c && r.name == "helper")
        .unwrap();
    assert_eq!(engine.graph().resolve(&call).len(), 1);
}

#[test]
fn path_aware_import_disambiguates_by_module_tree() {
    let mut engine = Engine::new();
    // Two modules each define `helper`; main imports specifically crate::foo.
    let foo = engine.open("src/foo.rs", "pub fn helper() -> i32 { 1 }\n");
    engine.open("src/bar.rs", "pub fn helper() -> i32 { 2 }\n");
    let main = engine.open(
        "src/main.rs",
        "use crate::foo::helper;\nfn run() -> i32 { helper() }\n",
    );

    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == main && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    // Resolves to src/foo.rs specifically — not the same-named helper in bar.
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, foo);
}

#[test]
fn super_import_resolves_to_the_parent_module() {
    let mut engine = Engine::new();
    let app = engine.open("src/app.rs", "pub fn helper() -> i32 { 0 }\n");
    engine.open("src/other.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy
    let sub = engine.open(
        "src/app/sub.rs",
        "use super::helper;\nfn run() -> i32 { helper() }\n",
    );

    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == sub && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    // `super` from module ["app","sub"] is ["app"] -> src/app.rs, not the decoy.
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, app);
}

#[test]
fn member_new_and_attribute_usages_are_captured() {
    // TypeScript: `new Foo()` counts as a use of Foo.
    let mut ts = Engine::new();
    let f = ts.open(
        "a.ts",
        "class Foo {}\nfunction run() { return new Foo(); }\n",
    );
    let foo = ts
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == f && d.name == "Foo")
        .unwrap();
    assert_eq!(ts.graph().usages(&foo).len(), 1);

    // Python: `C.x` counts as a use of C.
    let mut py = Engine::new();
    let p = py.open(
        "a.py",
        "class C:\n    x = 1\n\ndef run():\n    return C.x\n",
    );
    let c = py
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == p && d.name == "C")
        .unwrap();
    assert!(!py.graph().usages(&c).is_empty());
}

#[test]
fn supports_go_and_javascript() {
    let mut engine = Engine::new();
    let g = engine.open(
        "s.go",
        "func helper() int { return 0 }\nfunc run() int { return helper() }\n",
    );
    let j = engine.open(
        "s.js",
        "function helper() { return 0; }\nfunction run() { return helper(); }\n",
    );

    let go_helper = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == g && d.name == "helper")
        .unwrap();
    let js_helper = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == j && d.name == "helper")
        .unwrap();

    // Each `helper` is used once in its own language, and never crosses.
    assert_eq!(engine.graph().usages(&go_helper).len(), 1);
    assert_eq!(engine.graph().usages(&js_helper).len(), 1);
}

#[test]
fn supports_java_and_c() {
    let mut engine = Engine::new();
    let j = engine.open(
        "A.java",
        "class A {\n  int helper() { return 0; }\n  int run() { return helper(); }\n}\n",
    );
    let c = engine.open(
        "m.c",
        "int helper() { return 0; }\nint run() { return helper(); }\n",
    );

    let jh = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == j && d.name == "helper")
        .unwrap();
    let ch = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == c && d.name == "helper")
        .unwrap();

    // Each `helper` is called once in its own language, and never crosses.
    assert_eq!(engine.graph().usages(&jh).len(), 1);
    assert_eq!(engine.graph().usages(&ch).len(), 1);
    // Both languages produce syntax highlighting from their grammar queries.
    assert!(!engine.highlights(j).is_empty());
    assert!(!engine.highlights(c).is_empty());
}

#[test]
fn resolves_method_calls_by_receiver_type() {
    let src = "struct Config {}\n\
impl Config {\n    fn level(&self) -> i32 { 0 }\n}\n\
fn f(c: Config) -> i32 { c.level() }\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);

    // The `level` in `c.level()` (the last occurrence) — resolve by c's type.
    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "level");
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}

#[test]
fn infers_types_through_call_returns() {
    let src = "struct Config {}\n\
impl Config {\n    fn new() -> Config { Config {} }\n    fn level(&self) -> i32 { 0 }\n}\n\
fn make() -> Config { Config {} }\n\
fn f() -> i32 {\n    let x = make();\n    let y = Config::new();\n    x.level()\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);
    let at = src.find("x.level()").unwrap();

    // `let x = make()` -> x: Config (make's return type).
    assert_eq!(engine.type_of(file, "x", at).as_deref(), Some("Config"));
    // `let y = Config::new()` -> y: Config (new's return type).
    assert_eq!(engine.type_of(file, "y", at).as_deref(), Some("Config"));
    // ...so x.level() resolves to Config::level.
    let call = src.rfind("level").unwrap() + 1;
    assert_eq!(engine.resolve_method_call(file, call).len(), 1);
}

#[test]
fn infers_types_through_cross_file_returns() {
    // `make` and `Config` live in a.rs; b.rs calls `make()` and uses the result.
    let a = "struct Config {}\n\
impl Config {\n    fn level(&self) -> i32 { 0 }\n}\n\
pub fn make() -> Config { Config {} }\n";
    let b = "fn f() -> i32 {\n    let x = make();\n    x.level()\n}\n";
    let mut engine = Engine::new();
    engine.open("a.rs", a);
    let bf = engine.open("b.rs", b);
    let at = b.find("x.level()").unwrap();

    // x's type comes from make's return type, defined in the OTHER file.
    assert_eq!(engine.type_of(bf, "x", at).as_deref(), Some("Config"));
    // ...and x.level() resolves to Config::level, also in the other file.
    let call = b.rfind("level").unwrap() + 1;
    assert_eq!(engine.resolve_method_call(bf, call).len(), 1);
}

#[test]
fn infers_types_through_references() {
    // A `&Config` parameter and a `&receiver` both resolve the method.
    let src = "struct Config {}\n\
impl Config {\n    fn level(&self) -> i32 { 0 }\n}\n\
fn f(c: &Config) -> i32 { c.level() }\n\
fn g(c: Config) -> i32 { (&c).level() }\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);

    // `c: &Config` — the `&` no longer defeats inference.
    let at = src.find("c.level()").unwrap();
    assert_eq!(engine.type_of(file, "c", at).as_deref(), Some("Config"));
    let call = src.find("c.level()").unwrap() + 2;
    assert_eq!(engine.resolve_method_call(file, call).len(), 1);

    // `(&c).level()` — reference + parenthesized receiver.
    let paren = src.find("(&c).level()").unwrap() + "(&c).".len() + 1;
    assert_eq!(engine.resolve_method_call(file, paren).len(), 1);
}

#[test]
fn infers_types_through_method_chains() {
    // Config::build() -> Widget; Widget::render() -> Frame. A chain
    // `Config::build().render()` should resolve `.render` on Widget, and
    // a further `.frame()`-style method resolves on Frame.
    let src = "struct Config {}\nstruct Widget {}\nstruct Frame {}\n\
impl Config {\n    fn build(&self) -> Widget { Widget {} }\n}\n\
impl Widget {\n    fn render(&self) -> Frame { Frame {} }\n}\n\
impl Frame {\n    fn show(&self) -> i32 { 0 }\n}\n\
fn f(c: Config) -> i32 {\n    let w = c.build();\n    w.render().show()\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);

    // `let w = c.build()` -> w: Widget (build's return type via c: Config).
    let at = src.find("w.render()").unwrap();
    assert_eq!(engine.type_of(file, "w", at).as_deref(), Some("Widget"));

    // `w.render()` resolves to Widget::render.
    let render = src.find(".render()").unwrap() + 1;
    let r = engine.resolve_method_call(file, render);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].container.as_deref(), Some("Widget"));

    // `w.render().show()` — `.show` resolves on the chain's Frame return type.
    let show = src.find(".show()").unwrap() + 1;
    let s = engine.resolve_method_call(file, show);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].container.as_deref(), Some("Frame"));
}

#[test]
fn infers_variable_types() {
    let src = "struct Config {}\n\
fn f(c: Config) {\n    let d: Config = c;\n    let e = Config {};\n}\n";
    let mut engine = Engine::new();
    let f = engine.open("t.rs", src);
    // A byte inside the function body, where c/d/e are all in scope.
    let at = src.find("let e").unwrap();

    assert_eq!(engine.type_of(f, "c", at).as_deref(), Some("Config")); // param
    assert_eq!(engine.type_of(f, "d", at).as_deref(), Some("Config")); // typed let
    assert_eq!(engine.type_of(f, "e", at).as_deref(), Some("Config")); // struct-literal let
    assert_eq!(engine.type_of(f, "nope", at), None);
}

#[test]
fn type_aliases_and_path_usages_resolve() {
    let mut engine = Engine::new();
    engine.open("t.rs", "pub type Id = u32;\nenum Sev { Error }\n");
    // `Id` (a type alias) is used as a type; `Sev` is used via a path expression.
    engine.open(
        "g.rs",
        "use crate::t::{Id, Sev};\nfn f(x: Id) -> i32 { let _ = Sev::Error; 0 }\n",
    );
    // Both imports are used and both references resolve — no diagnostics.
    let diags = engine.graph().diagnostics();
    assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
}

#[test]
fn use_list_imports_are_recognized() {
    let mut engine = Engine::new();
    let types = engine.open("types.rs", "struct FileId {}\nstruct Symbol {}\n");
    // A use-list import from module `types` brings both names in.
    let g = engine.open(
        "graph.rs",
        "use crate::types::{FileId, Symbol};\nfn f(a: FileId, b: Symbol) {}\n",
    );

    // Both type references resolve to types.rs; nothing is unresolved.
    assert!(engine.graph().diagnostics().is_empty());
    let file_id_ref = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == g && r.name == "FileId")
        .unwrap();
    let target = engine.graph().resolve(&file_id_ref);
    assert_eq!(target.first().map(|d| d.file), Some(types));
}

#[test]
fn module_qualified_import_resolves_to_the_named_file() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", "fn helper() -> i32 { 1 }\n");
    engine.open("b.rs", "fn helper() -> i32 { 2 }\n"); // also defines `helper`
                                                       // c imports specifically from module `a`, so `helper` must resolve to a.rs.
    let c = engine.open("c.rs", "use a::helper;\nfn run() -> i32 { helper() }\n");

    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == c && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, a);
}

#[test]
fn captures_type_definitions_with_kinds() {
    let src = "struct Config { level: i32 }\nenum Mode { On, Off }\ntrait Run { fn go(&self); }\nfn run() -> i32 { 0 }\n";
    let mut engine = Engine::new();
    engine.open("k.rs", src);

    let kind = |name: &str| {
        engine
            .graph()
            .definitions()
            .into_iter()
            .find(|d| d.name == name)
            .map(|d| d.kind)
    };
    assert_eq!(kind("Config"), Some(SymbolKind::Struct));
    assert_eq!(kind("Mode"), Some(SymbolKind::Enum));
    assert_eq!(kind("Run"), Some(SymbolKind::Trait));
    assert_eq!(kind("run"), Some(SymbolKind::Function));
}

#[test]
fn type_usages_resolve_to_the_type_definition() {
    let src = "struct Config { level: i32 }\n\
fn take(c: Config) -> Config { c }\n\
struct Wrap { inner: Config }\n";
    let mut engine = Engine::new();
    engine.open("t.rs", src);

    let config = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "Config")
        .unwrap();
    assert_eq!(config.kind, SymbolKind::Struct);
    assert_eq!(engine.graph().usages(&config).len(), 3);
}

#[test]
fn nested_definition_shadows_outer() {
    let mut engine = Engine::new();
    engine.open("n.rs", NESTED_RS);
    let defs = engine.graph().definitions();

    let outer = defs
        .iter()
        .find(|d| d.name == "helper" && d.scope.is_none())
        .unwrap();
    let inner = defs
        .iter()
        .find(|d| d.name == "helper" && d.scope.is_some())
        .unwrap();

    assert_eq!(engine.graph().usages(inner).len(), 1);
    assert_eq!(engine.graph().usages(outer).len(), 1);
}

#[test]
fn symbol_at_finds_the_definition_under_the_cursor() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", A_RS);
    let byte = def_at(&engine, a, "helper");
    let sym = engine.graph().symbol_at(a, byte + 1).unwrap();
    assert_eq!(sym.name, "helper");
}
