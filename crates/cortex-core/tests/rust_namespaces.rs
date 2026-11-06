// rust keeps modules and types apart from functions and values: one name can
// be a `mod` and a `fn` at once. A call names a value, never a module; a path
// qualifier (`env::` in `env::var`) names a module or type, never a function.
// just has `mod tempdir;` next to `use tempdir::tempdir;`, and `fn env` next
// to `std::env` paths.
use cortex_core::{Engine, SymbolKind};

const LIB: &str = "mod tempdir;\nmod c;\nuse crate::tempdir::tempdir;\n\
use std::env;\n\
pub fn env_of() {}\n\
pub fn env() {}\n\
fn a() { let _ = env::var(\"y\"); }\n";
const C: &str = "use super::*;\nfn x() { let _ = tempdir(); }\n";

fn engine() -> Engine {
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/lib.rs".into(), LIB.into()),
        ("src/tempdir.rs".into(), "pub fn tempdir() {}\n".into()),
        ("src/c.rs".into(), C.into()),
    ]);
    e
}

fn kinds_at(e: &Engine, path: &str, src: &str, needle: &str) -> Vec<SymbolKind> {
    let f = e.id_of(path).unwrap();
    let at = src.find(needle).unwrap();
    let r = e.graph().symbol_at(f, at).cloned().unwrap();
    e.graph().resolve(&r).iter().map(|d| d.kind).collect()
}

#[test]
fn a_call_through_a_glob_never_names_the_module() {
    let e = engine();
    let k = kinds_at(&e, "src/c.rs", C, "tempdir()");
    assert!(!k.contains(&SymbolKind::Module), "{k:?}");
    assert!(!k.is_empty());
}

#[test]
fn the_module_does_not_list_the_call() {
    let e = engine();
    let m = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.kind == SymbolKind::Module && d.name == "tempdir")
        .unwrap();
    let c = e.id_of("src/c.rs").unwrap();
    assert!(!e.graph().usages(&m).iter().any(|u| u.file == c));
}

#[test]
fn a_path_qualifier_never_names_a_function() {
    let e = engine();
    let k = kinds_at(&e, "src/lib.rs", LIB, "env::var");
    assert!(!k.contains(&SymbolKind::Function), "{k:?}");
}

#[test]
fn the_function_does_not_list_the_path() {
    let e = engine();
    let env = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "env" && d.kind == SymbolKind::Function)
        .unwrap();
    assert!(e.graph().usages(&env).is_empty());
}
