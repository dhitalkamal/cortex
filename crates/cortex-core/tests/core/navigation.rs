use cortex_core::Engine;

#[test]
fn call_hierarchy_lists_callers_and_callees() {
    let src = "fn a() { b(); c(); }\nfn b() { c(); }\nfn c() {}\n";
    let mut engine = Engine::new();
    let f = engine.open("h.rs", src);

    let mut callers_c: Vec<String> = engine.callers(f, "c").into_iter().map(|s| s.name).collect();
    callers_c.sort();
    assert_eq!(callers_c, vec!["a", "b"]);

    let mut callees_a: Vec<String> = engine.callees(f, "a").into_iter().map(|s| s.name).collect();
    callees_a.sort();
    assert_eq!(callees_a, vec!["b", "c"]);

    assert!(engine.callees(f, "c").is_empty());
}

#[test]
fn type_hierarchy_lists_implementors_and_supertypes() {
    let src = "trait Draw {}\nstruct Button {}\nstruct Slider {}\n\
impl Draw for Button {}\nimpl Draw for Slider {}\n";
    let mut engine = Engine::new();
    engine.open("t.rs", src);

    let mut subs: Vec<String> = engine
        .subtypes("Draw")
        .into_iter()
        .map(|s| s.name)
        .collect();
    subs.sort();
    assert_eq!(subs, vec!["Button", "Slider"]);

    let supers: Vec<String> = engine
        .supertypes("Button")
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(supers, vec!["Draw"]);
}

#[test]
fn type_hierarchy_handles_python_inheritance() {
    let mut engine = Engine::new();
    engine.open(
        "p.py",
        "class Base:\n    pass\n\nclass Derived(Base):\n    pass\n",
    );
    let subs: Vec<String> = engine
        .subtypes("Base")
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(subs, vec!["Derived"]);
}

#[test]
fn methods_are_associated_with_their_type() {
    use cortex_core::SymbolKind;
    let src = "struct Config {}\nimpl Config {\n    fn new() -> Config { Config {} }\n    fn level(&self) -> i32 { 0 }\n}\nfn free() {}\n";
    let mut engine = Engine::new();
    engine.open("c.rs", src);

    let mut methods: Vec<String> = engine
        .graph()
        .methods_of("Config")
        .into_iter()
        .map(|s| {
            assert_eq!(s.kind, SymbolKind::Method);
            s.name
        })
        .collect();
    methods.sort();
    assert_eq!(methods, vec!["level", "new"]);
    // A free function is not a method of any type.
    assert!(engine.graph().methods_of("free").is_empty());
}

#[test]
fn open_files_lists_every_open_file() {
    let mut engine = Engine::new();
    engine.open("a.rs", "fn a() {}\n");
    engine.open("b.rs", "fn b() {}\n");
    engine.open("m.py", "def c():\n    pass\n");
    assert_eq!(engine.open_files().len(), 3);
}

#[test]
fn dependency_analysis_tracks_cross_file_edges() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", "fn helper() -> i32 { 0 }\n");
    let b = engine.open(
        "b.rs",
        "use crate::helper;\nfn compute() -> i32 { helper() }\n",
    );

    assert_eq!(engine.dependencies_of(b), vec![a]);
    assert_eq!(engine.dependents_of(a), vec![b]);
    assert!(engine.dependencies_of(a).is_empty());
    assert!(engine.dependents_of(b).is_empty());
}
