// goto-definition on the `Self` keyword: inside an impl it lands on the impl
// header (rust-analyzer's answer) and then on the self type's declaration;
// inside a trait on the trait header; inside a type's own definition on that
// type.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

const MAIN: &str = "\
pub enum Token {
    A,
    B(u8),
}

impl Token {
    pub fn a() -> Self {
        Self::A
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::B(_) => Ok(()),
            _ => Ok(()),
        }
    }
}

pub trait Shape {
    fn same(&self) -> Self;
}

pub struct Node {
    next: Option<Box<Self>>,
}

impl Foreign for String { fn f() -> Self { todo!() } }
pub struct Wrapper;
impl Clone for Wrapper {
    fn clone(&self) -> Self {
        Wrapper
    }
}
pub trait Named { fn named() -> Self; }
impl<T: Clone> Named for T { fn named() -> Self { todo!() } }
pub struct Gen<S>(S);
impl<S> Gen<S> { fn g(s: S) -> Self { Gen(s) } }
impl<A> Named
    for Gen<A>
{
    fn named() -> Self { todo!() }
}
";

fn project() -> PathBuf {
    // tests run in parallel: each gets its own directory, or one test's
    // remove_dir_all races another's load
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("cortex_selfgoto_{}_{n}", std::process::id()));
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

fn agent(root: &Path) -> Agent {
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    a
}

/// goto at the `Self` that starts `needle`, as line numbers in lib.rs
fn goto_lines(a: &Agent, root: &Path, needle: &str) -> Vec<usize> {
    let lib = root.join("src/lib.rs");
    let f = a.id_of(lib.to_str().unwrap()).unwrap();
    let at = MAIN.find(needle).unwrap() + needle.find("Self").unwrap();
    a.goto_definition(f, at)
        .into_iter()
        .map(|l| l.line)
        .collect()
}

#[test]
fn self_in_an_inherent_impl_goes_to_the_impl_then_the_type() {
    let root = project();
    let a = agent(&root);
    assert_eq!(
        goto_lines(&a, &root, "-> Self {\n        Self::A"),
        vec![6, 1]
    );
    assert_eq!(goto_lines(&a, &root, "Self::A"), vec![6, 1]);
}

#[test]
fn self_in_a_trait_impl_goes_to_that_impl_then_the_type() {
    let root = project();
    let a = agent(&root);
    assert_eq!(goto_lines(&a, &root, "Self::B(_)"), vec![12, 1]);
}

#[test]
fn self_in_a_trait_goes_to_the_trait() {
    let root = project();
    let a = agent(&root);
    assert_eq!(goto_lines(&a, &root, "Self;\n}"), vec![21]);
}

#[test]
fn self_in_a_type_definition_goes_to_that_type() {
    let root = project();
    let a = agent(&root);
    assert_eq!(goto_lines(&a, &root, "Self>>"), vec![25]);
}

#[test]
fn self_of_a_type_outside_the_project_stops_at_the_impl() {
    let root = project();
    let a = agent(&root);
    assert_eq!(goto_lines(&a, &root, "Self { todo"), vec![29]);
}

#[test]
fn self_in_an_impl_declared_after_its_type() {
    let root = project();
    let a = agent(&root);
    assert_eq!(
        goto_lines(&a, &root, "-> Self {\n        Wrapper"),
        vec![31, 30]
    );
}

#[test]
fn self_in_a_blanket_impl_is_just_the_impl() {
    let root = project();
    let a = agent(&root);
    assert_eq!(
        goto_lines(&a, &root, "for T { fn named() -> Self"),
        vec![37]
    );
}

#[test]
fn self_of_a_generic_type_reaches_the_type() {
    let root = project();
    let a = agent(&root);
    assert_eq!(goto_lines(&a, &root, "Self { Gen(s)"), vec![39, 38]);
}

#[test]
fn a_multi_line_impl_lands_on_its_self_type() {
    let root = project();
    let a = agent(&root);
    // rust-analyzer lands on the `for Gen<A>` line, not on `impl`
    assert_eq!(goto_lines(&a, &root, "Self { todo!() }\n}"), vec![41, 38]);
}
