// the per-language visibility model: each definition carries an `exported` bit
// (Rust `pub`, TS `export`, Go capitalization, Java non-private, Python
// non-underscore). it defaults to exported when unknown so nothing public is
// ever mistaken for private. this is the model the "public API surface" report
// builds on; it deliberately does NOT drive unused-detection, since the engine's
// open-world view can't prove a top-level definition unused.
use cortex_core::Engine;

// the `exported` flag of the definition named `name`.
fn exported(engine: &Engine, name: &str) -> bool {
    engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition `{name}`"))
        .exported
}

#[test]
fn rust_pub_is_exported() {
    let mut engine = Engine::new();
    engine.open(
        "t.rs",
        "pub fn a() {}\nfn b() {}\npub struct S {}\nstruct T {}\n",
    );
    assert!(exported(&engine, "a"));
    assert!(!exported(&engine, "b"));
    assert!(exported(&engine, "S"));
    assert!(!exported(&engine, "T"));
}

#[test]
fn go_capitalized_is_exported() {
    let mut engine = Engine::new();
    engine.open(
        "t.go",
        "func Exported() int { return 0 }\nfunc private() int { return 0 }\n",
    );
    assert!(exported(&engine, "Exported"));
    assert!(!exported(&engine, "private"));
}

#[test]
fn ts_export_keyword_is_exported() {
    let mut engine = Engine::new();
    engine.open(
        "t.ts",
        "export function a() {}\nfunction b() {}\nexport class C {}\n",
    );
    assert!(exported(&engine, "a"));
    assert!(!exported(&engine, "b"));
    assert!(exported(&engine, "C"));
}

#[test]
fn java_private_is_not_exported() {
    let mut engine = Engine::new();
    engine.open(
        "K.java",
        "class K {\n\
\x20 private int a() { return 0; }\n\
\x20 public int b() { return 0; }\n\
\x20 int c() { return 0; }\n\
}\n",
    );
    assert!(!exported(&engine, "a"));
    assert!(exported(&engine, "b"));
    // package-private is reachable within the package, so conservatively exported.
    assert!(exported(&engine, "c"));
}

#[test]
fn python_underscore_is_private_but_dunder_is_not() {
    let mut engine = Engine::new();
    engine.open(
        "t.py",
        "def foo():\n    pass\ndef _bar():\n    pass\nclass C:\n    def __init__(self):\n        pass\n",
    );
    assert!(exported(&engine, "foo"));
    assert!(!exported(&engine, "_bar"));
    // dunder methods are implicitly called, so not treated as private.
    assert!(exported(&engine, "__init__"));
}
