// receivers declared with a generic type (`&Wrapper<'_, T>` param, `-> Wrapper<W>`
// return, `let x: Wrapper<u8>`) keep their head type for method lookup. std
// containers (`Option<T>`, `Vec<T>`) are not project types and stay unresolved.
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

const MAIN: &str = "\
pub struct Wrapper<'a, T> { pub inner: &'a T }
impl<'a, T> Wrapper<'a, T> {
    pub fn get(&self) -> u8 { 0 }
    pub fn count(&self) -> u8 { 0 }
}

pub struct Maker;
impl Maker {
    pub fn make<'a, W>(&self, w: &'a W) -> Wrapper<'a, W> { Wrapper { inner: w } }
    pub fn make_ref<'a, W>(&self, w: &'a W) -> &Wrapper<'a, W> { todo!() }
}

pub fn count() -> u8 { 1 }
pub fn open() -> Wrapper<'static, u8> { todo!() }

pub fn by_ref(w: &Wrapper<'_, u8>) -> u8 { w.get() }
pub fn by_value(w: Wrapper<'_, u8>) -> u8 { w.get() }
pub fn by_mut(w: &mut Wrapper<u8>) -> u8 { w.get() }
pub fn from_return(m: &Maker) -> u8 { let w = m.make(&1); w.get() }
pub fn from_ref_return(m: &Maker) -> u8 { m.make_ref(&1).get() }
pub fn from_let(w: Wrapper<u8>) -> u8 { let x: Wrapper<u8> = w; x.get() }
pub fn std_option(o: Option<u8>) -> u8 { o.count() }
pub fn std_chain(o: Option<u8>) -> u8 { o.open().get() }
";

fn project() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("cortex_gentype_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", MAIN),
    ] {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    root
}

/// goto lines (1-based) at `word` inside the first occurrence of `needle`
fn goto_lines(needle: &str, word: &str) -> Vec<usize> {
    let root = project();
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let lib = root.join("src/lib.rs");
    let f = a.id_of(lib.to_str().unwrap()).unwrap();
    let at = MAIN.find(needle).unwrap() + needle.find(word).unwrap();
    a.goto_definition(f, at)
        .into_iter()
        .map(|l| l.line)
        .collect()
}

#[test]
fn param_by_ref_by_value_and_by_mut() {
    assert_eq!(goto_lines("w.get() }\npub fn by_value", "get"), vec![3]);
    assert_eq!(goto_lines("{ w.get() }\npub fn by_mut", "get"), vec![3]);
    assert_eq!(
        goto_lines("{ w.get() }\npub fn from_return", "get"),
        vec![3]
    );
}

#[test]
fn return_type_by_value_and_by_ref() {
    assert_eq!(
        goto_lines("w.get() }\npub fn from_ref_return", "get"),
        vec![3]
    );
    assert_eq!(goto_lines("make_ref(&1).get()", "get"), vec![3]);
}

#[test]
fn let_with_a_generic_annotation() {
    assert_eq!(goto_lines("x.get()", "get"), vec![3]);
}

#[test]
fn std_containers_do_not_resolve_to_a_free_fn() {
    // `Option<u8>.count()` is not the project's `Wrapper::count` nor free `count`
    assert!(goto_lines("o.count()", "count").is_empty());
}

#[test]
fn std_container_method_does_not_borrow_a_free_fn_return() {
    // `Option::open` is not the project's free `open`, so its result is untyped
    assert!(goto_lines("o.open().get()", "get").is_empty());
}
