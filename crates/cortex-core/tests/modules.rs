// path-aware, import-gated cross-file resolution for Python and TypeScript.
// when several files define the same name, the import in the referencing file
// must select the RIGHT one by its module/specifier, not fall back to the
// permissive "any same-language file" rule. mirrors the Rust cases
// path_aware_import_disambiguates_by_module_tree / super_import_resolves in
// resolution.rs.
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

// --- Python ---

#[test]
fn python_absolute_import_disambiguates() {
    let mut engine = Engine::new();
    let a = engine.open("a.py", "def helper() -> int:\n    return 0\n");
    engine.open("b.py", "def helper() -> int:\n    return 1\n"); // decoy
    let main = engine.open(
        "main.py",
        "from a import helper\ndef run() -> int:\n    return helper()\n",
    );

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1, "must pick only a.helper, not the b decoy");
    assert_eq!(target[0].file, a);
}

#[test]
fn python_relative_import_resolves_within_package() {
    let mut engine = Engine::new();
    let foo = engine.open("pkg/foo.py", "def helper() -> int:\n    return 0\n");
    engine.open("pkg/bar.py", "def helper() -> int:\n    return 1\n"); // decoy
    let main = engine.open(
        "pkg/main.py",
        "from .foo import helper\ndef run() -> int:\n    return helper()\n",
    );

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1, "must pick pkg/foo, not pkg/bar");
    assert_eq!(target[0].file, foo);
}

#[test]
fn python_parent_relative_import_climbs_packages() {
    let mut engine = Engine::new();
    let a = engine.open("a/a.py", "def helper() -> int:\n    return 0\n");
    engine.open("a/b/other.py", "def helper() -> int:\n    return 9\n"); // decoy
                                                                         // from a/b/main.py, `from ..a import helper` -> package a, module a.a.
    let main = engine.open(
        "a/b/main.py",
        "from ..a import helper\ndef run() -> int:\n    return helper()\n",
    );

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, a);
}

#[test]
fn module_match_never_crosses_languages() {
    // a python and a typescript file share the module path ["a"]. a python
    // import of `a` must resolve to the python file, never the typescript one.
    let mut engine = Engine::new();
    let apy = engine.open("a.py", "def helper() -> int:\n    return 0\n");
    engine.open("a.ts", "export function helper(): number { return 0; }\n");
    let main = engine.open(
        "main.py",
        "from a import helper\ndef run() -> int:\n    return helper()\n",
    );

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, apy);
}

// --- TypeScript ---

#[test]
fn ts_relative_import_disambiguates() {
    let mut engine = Engine::new();
    let foo = engine.open("foo.ts", "export function helper(): number { return 0; }\n");
    engine.open("bar.ts", "export function helper(): number { return 1; }\n"); // decoy
    let main = engine.open(
        "main.ts",
        "import { helper } from './foo';\nfunction run(): number { return helper(); }\n",
    );

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1, "must pick ./foo, not the bar decoy");
    assert_eq!(target[0].file, foo);
}

#[test]
fn ts_parent_relative_import_climbs_directories() {
    let mut engine = Engine::new();
    let a = engine.open(
        "src/lib/a.ts",
        "export function helper(): number { return 0; }\n",
    );
    engine.open(
        "src/lib/b.ts",
        "export function helper(): number { return 1; }\n",
    ); // decoy
    let main = engine.open(
        "src/lib/sub/main.ts",
        "import { helper } from '../a';\nfunction run(): number { return helper(); }\n",
    );

    let target = resolve_ref(&engine, main, "helper");
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].file, a);
}
