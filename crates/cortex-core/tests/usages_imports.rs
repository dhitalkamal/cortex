// the import lines that bring a definition into another file: rust `use`
// (including `pub use` re-exports) and python `from x import`. find-usages
// lists them next to call sites, so "who imports this" has an answer too.
use cortex_core::Engine;

// the def named `name` in `file`.
fn def_in(engine: &Engine, file: u32, name: &str) -> cortex_core::Symbol {
    engine
        .graph()
        .definitions()
        .into_iter()
        .find(|s| s.file == file && s.name == name)
        .expect("def not found")
}

// (file, line text) of each importer, sorted.
fn importers(engine: &Engine, file: u32, name: &str) -> Vec<(u32, usize)> {
    let mut v: Vec<(u32, usize)> = engine
        .graph()
        .importers(&def_in(engine, file, name))
        .iter()
        .map(|s| (s.file, s.start_byte))
        .collect();
    v.sort();
    v
}

#[test]
fn rust_use_and_pub_use_lines_import_the_def() {
    let mut engine = Engine::new();
    let scope = engine.open("src/scope.rs", "pub fn helper() -> i32 { 1 }\n");
    let other = engine.open("src/other.rs", "pub fn helper() -> i32 { 9 }\n"); // decoy
    let symbols = engine.open("src/symbols.rs", "pub(crate) use crate::scope::helper;\n");
    let user = engine.open(
        "src/user.rs",
        "use crate::symbols::helper;\nfn run() -> i32 { helper() }\n",
    );
    let decoy_user = engine.open(
        "src/decoy.rs",
        "use crate::other::helper;\nfn run() -> i32 { helper() }\n",
    );

    let got = importers(&engine, scope, "helper");
    let reexport = "pub(crate) use crate::scope::".len();
    let plain = "use crate::symbols::".len();
    assert_eq!(got, vec![(symbols, reexport), (user, plain)]);
    assert_eq!(
        importers(&engine, other, "helper"),
        vec![(decoy_user, "use crate::other::".len())]
    );
}

#[test]
fn python_from_import_imports_the_def() {
    let mut engine = Engine::new();
    let a = engine.open("a.py", "def helper():\n    return 1\n");
    engine.open("b.py", "def helper():\n    return 2\n"); // decoy
    let main = engine.open("main.py", "from a import helper\nhelper()\n");

    assert_eq!(
        importers(&engine, a, "helper"),
        vec![(main, "from a import ".len())]
    );
}
