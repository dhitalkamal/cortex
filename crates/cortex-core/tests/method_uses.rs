// a method call whose receiver type is unknown counts as a possible use of
// every same-named method in the language, so unused-method detection and
// outline counts never call a live method dead. precise hits (self, typed
// receivers) stay precise and a receiver typed as another type does not count.
use cortex_core::index::Index;
use cortex_core::{Engine, Intent, Symbol, SymbolKind, SymbolRole};

fn load(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
}

fn method(engine: &Engine, name: &str, container: &str) -> Symbol {
    engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| {
            d.name == name
                && d.kind == SymbolKind::Method
                && d.container.as_deref() == Some(container)
        })
        .unwrap_or_else(|| panic!("no method {container}.{name}"))
}

fn use_count(engine: &Engine, def: &Symbol) -> usize {
    Index::new(engine.graph()).resolve_all().use_count(def)
}

fn messages(engine: &Engine) -> Vec<String> {
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

const PY_CLASS: &str = "class Store:\n    def save(self):\n        return 1\n";

#[test]
fn python_untyped_receiver_counts_as_possible_use() {
    let engine = load(&[
        ("store.py", PY_CLASS),
        ("app.py", "def run(thing):\n    thing.save()\n"),
    ]);
    let save = method(&engine, "save", "Store");
    assert_eq!(use_count(&engine, &save), 1);
    // precise find-usages stays precise: the call is only a possible use
    assert!(engine.graph().usages(&save).is_empty());
    assert_eq!(engine.graph().possible_usages(&save).len(), 1);
    let msgs = messages(&engine);
    assert!(msgs.iter().all(|m| !m.contains("unused")), "{msgs:?}");
}

#[test]
fn method_nobody_calls_is_still_reported_unused() {
    let engine = load(&[
        ("store.py", PY_CLASS),
        ("app.py", "def run(thing):\n    thing.load()\n"),
    ]);
    let save = method(&engine, "save", "Store");
    assert_eq!(use_count(&engine, &save), 0);
    let msgs = messages(&engine);
    assert!(
        msgs.contains(&"unused method `save`".to_string()),
        "{msgs:?}"
    );
}

#[test]
fn python_property_access_counts_as_use() {
    let engine = load(&[
        (
            "m.py",
            "class A:\n    @property\n    def size(self):\n        return 1\n",
        ),
        ("n.py", "def f(a):\n    return a.size\n"),
    ]);
    let size = method(&engine, "size", "A");
    assert_eq!(use_count(&engine, &size), 1);
}

#[test]
fn rust_untyped_receiver_counts_as_possible_use() {
    let engine = load(&[
        (
            "src/lib.rs",
            "pub struct W;\nimpl W {\n    fn go(&self) {}\n}\n",
        ),
        ("src/app.rs", "fn drive(x: i32) { make(x).go(); }\n"),
    ]);
    let go = method(&engine, "go", "W");
    assert_eq!(use_count(&engine, &go), 1);
    let msgs = messages(&engine);
    assert!(
        msgs.iter().all(|m| !m.contains("unused method")),
        "{msgs:?}"
    );
}

#[test]
fn go_selector_call_counts_as_possible_use() {
    let engine = load(&[
        (
            "a.go",
            "package a\ntype Engine struct{}\nfunc (e *Engine) run() {}\n",
        ),
        (
            "b.go",
            "package a\nfunc mk() int { return 1 }\nfunc drive() { mk().run() }\n",
        ),
    ]);
    let run = method(&engine, "run", "Engine");
    assert_eq!(use_count(&engine, &run), 1);
}

#[test]
fn ts_member_call_counts_as_possible_use() {
    let engine = load(&[
        ("a.ts", "export class Repo {\n  fetch() { return 1; }\n}\n"),
        ("b.ts", "export function go(r) { return r.fetch(); }\n"),
    ]);
    let fetch = method(&engine, "fetch", "Repo");
    assert_eq!(use_count(&engine, &fetch), 1);
}

#[test]
fn possible_use_does_not_cross_languages() {
    let engine = load(&[
        ("store.py", PY_CLASS),
        ("app.ts", "export function run(t) { t.save(); }\n"),
    ]);
    let save = method(&engine, "save", "Store");
    assert_eq!(use_count(&engine, &save), 0);
}

#[test]
fn self_call_resolves_to_its_own_type_only() {
    let engine = load(&[(
        "src/lib.rs",
        "struct A;\nstruct C;\n\
         impl A {\n    fn a(&self) { self.b(); }\n    fn b(&self) {}\n}\n\
         impl C {\n    fn b(&self) {}\n}\n",
    )]);
    let ab = method(&engine, "b", "A");
    let cb = method(&engine, "b", "C");
    assert_eq!(use_count(&engine, &ab), 1);
    assert_eq!(engine.graph().usages(&ab).len(), 1);
    assert_eq!(use_count(&engine, &cb), 0);
}

#[test]
fn typed_receiver_counts_only_for_its_type() {
    let engine = load(&[(
        "src/lib.rs",
        "struct A;\nstruct B;\n\
         impl A {\n    fn run(&self) {}\n}\n\
         impl B {\n    fn run(&self) {}\n}\n\
         fn drive(b: B) { b.run(); }\n",
    )]);
    assert_eq!(use_count(&engine, &method(&engine, "run", "B")), 1);
    assert_eq!(use_count(&engine, &method(&engine, "run", "A")), 0);
}

#[test]
fn receiver_typed_as_external_type_counts_for_nothing() {
    let engine = load(&[(
        "src/lib.rs",
        "struct A;\nimpl A {\n    fn push(&self) {}\n}\n\
         fn drive(v: Vec) { v.push(); }\n",
    )]);
    assert_eq!(use_count(&engine, &method(&engine, "push", "A")), 0);
}

#[test]
fn subclass_typed_receiver_may_reach_inherited_method() {
    let engine = load(&[(
        "m.py",
        "class Base:\n    def hello(self):\n        pass\n\
         class Child(Base):\n    pass\n\
         def f(c: Child):\n    c.hello()\n",
    )]);
    assert_eq!(use_count(&engine, &method(&engine, "hello", "Base")), 1);
}

#[test]
fn builtin_method_calls_stay_silent() {
    let engine = load(&[
        (
            "src/lib.rs",
            "pub fn make() -> i32 { 1 }\npub fn f() { make().len(); }\n",
        ),
        ("a.py", "def f(x):\n    x.append(1)\n"),
    ]);
    let msgs = messages(&engine);
    assert!(msgs.iter().all(|m| !m.contains("unresolved")), "{msgs:?}");
}

#[test]
fn member_refs_are_not_found_by_cursor_lookup() {
    let src = "def f(thing):\n    thing.save()\n";
    let engine = load(&[("store.py", PY_CLASS), ("app.py", src)]);
    let app = engine.id_of("app.py").unwrap();
    let at = src.find("save").unwrap();
    assert!(engine.graph().symbol_at(app, at).is_none());
}

#[test]
fn rename_does_not_rewrite_possible_uses() {
    let mut engine = load(&[
        ("store.py", PY_CLASS),
        ("app.py", "def run(thing):\n    thing.save()\n"),
        (
            "other.py",
            "class Other:\n    def save(self):\n        pass\n",
        ),
    ]);
    let store = engine.id_of("store.py").unwrap();
    let byte = PY_CLASS.find("save").unwrap();
    engine.apply(Intent::Rename {
        file: store,
        byte,
        to: "persist".into(),
    });
    assert!(engine.text(store).contains("def persist"));
    let app = engine.id_of("app.py").unwrap();
    assert!(engine.text(app).contains("thing.save()"));
    let other = engine.id_of("other.py").unwrap();
    assert!(engine.text(other).contains("def save"));
}

#[test]
fn rename_rewrites_precise_self_calls() {
    let src = "struct A;\nimpl A {\n    fn a(&self) { self.b(); }\n    fn b(&self) {}\n}\n";
    let mut engine = load(&[("src/lib.rs", src)]);
    let lib = engine.id_of("src/lib.rs").unwrap();
    let byte = src.find("fn b").unwrap() + 3;
    engine.apply(Intent::Rename {
        file: lib,
        byte,
        to: "c".into(),
    });
    assert!(engine.text(lib).contains("self.c()"));
    assert!(engine.text(lib).contains("fn c"));
}

#[test]
fn member_refs_have_their_own_role() {
    let engine = load(&[("app.py", "def run(t):\n    t.save()\n")]);
    // collect_role-based accessors never expose them as plain references
    assert!(engine
        .graph()
        .references()
        .iter()
        .all(|r| r.name != "save" || r.role != SymbolRole::MemberRef));
}

#[test]
fn python_self_call_may_reach_a_subclass_override() {
    let engine = load(&[(
        "m.py",
        "class Base:\n    def run(self):\n        self.step()\n    def step(self):\n        pass\n\
         class Child(Base):\n    def step(self):\n        pass\n",
    )]);
    assert_eq!(use_count(&engine, &method(&engine, "step", "Base")), 1);
    assert_eq!(use_count(&engine, &method(&engine, "step", "Child")), 1);
}

fn unused_methods(engine: &Engine) -> Vec<String> {
    messages(engine)
        .into_iter()
        .filter(|m| m.starts_with("unused method"))
        .collect()
}

#[test]
fn python_implicit_methods_are_never_unused() {
    let engine = load(&[(
        "m.py",
        "class TestT:\n    def __eq__(self, o):\n        return True\n\
         \x20   def test_thing(self):\n        pass\n\
         \x20   def setUp(self):\n        pass\n\
         \x20   def helper(self):\n        pass\n",
    )]);
    assert_eq!(unused_methods(&engine), vec!["unused method `helper`"]);
}

#[test]
fn ts_object_literal_methods_are_never_unused() {
    let engine = load(&[(
        "a.ts",
        "export function f() {\n  const o = { run() { return 1; } };\n  \
         class K {\n    go() { return 1; }\n  }\n  return [o, K];\n}\n",
    )]);
    assert_eq!(unused_methods(&engine), vec!["unused method `go`"]);
}

#[test]
fn rust_trait_impl_members_are_never_unused() {
    let engine = load(&[(
        "src/lib.rs",
        "trait Tr { fn go(&self); }\n\
         pub fn f() {\n    struct L;\n    impl Tr for L { fn go(&self) {} }\n    impl L { fn own(&self) {} }\n}\n",
    )]);
    assert_eq!(unused_methods(&engine), vec!["unused method `own`"]);
}

#[test]
fn generic_impl_methods_are_keyed_by_the_bare_type_name() {
    let engine = load(&[(
        "src/lib.rs",
        "pub struct W<T>(T);\n\
         impl<T> W<T> {\n    pub fn new(t: T) -> Self { W(t) }\n\
         \x20   fn go(&self) { self.inner(); }\n    fn inner(&self) {}\n}\n\
         pub fn f() { W::new(1); }\n",
    )]);
    assert_eq!(method(&engine, "new", "W").container.as_deref(), Some("W"));
    assert_eq!(use_count(&engine, &method(&engine, "new", "W")), 1);
    assert_eq!(use_count(&engine, &method(&engine, "inner", "W")), 1);
}

#[test]
fn same_named_members_of_different_trait_impls_are_not_duplicates() {
    let engine = load(&[(
        "src/lib.rs",
        "pub struct X<T>(T);\npub struct A;\npub struct B;\n\
         impl<T> From<A> for X<T> {\n    fn from(_: A) -> Self { loop {} }\n}\n\
         impl<T> From<B> for X<T> {\n    fn from(_: B) -> Self { loop {} }\n}\n",
    )]);
    let msgs = messages(&engine);
    assert!(msgs.iter().all(|m| !m.contains("duplicate")), "{msgs:?}");
}

#[test]
fn inherent_duplicate_method_is_still_an_error() {
    let engine = load(&[(
        "src/lib.rs",
        "pub struct X;\nimpl X {\n    fn a(&self) {}\n    fn a(&self) {}\n}\n",
    )]);
    let msgs = messages(&engine);
    assert!(
        msgs.contains(&"duplicate definition `a`".to_string()),
        "{msgs:?}"
    );
}
