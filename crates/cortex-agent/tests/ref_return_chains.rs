// method chains through builders that return `&mut Self` / `&Type`, and
// getters returning `&Type`: the receiver type survives the reference.
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

const MAIN: &str = "\
pub struct Built { pub n: u8 }
pub struct Cfg { pub trim: bool }
pub struct Builder { n: u8, cfg: Cfg }

impl Builder {
    pub fn new() -> Builder { Builder { n: 0, cfg: Cfg { trim: false } } }
    pub fn size(&mut self, n: u8) -> &mut Builder { self.n = n; self }
    pub fn flag(&mut self) -> &mut Self { self }
    pub fn peek(&self) -> &Self { self }
    pub fn cfg(&self) -> &Cfg { &self.cfg }
    pub fn build(&self) -> Built { Built { n: self.n } }
    pub fn check(&self) -> bool { self.cfg().trim }
}

pub struct Other;
impl Other {
    pub fn flag(&mut self) -> &mut Other { self }
    pub fn build(&self) -> u8 { 0 }
}

pub fn go() {
    let b = Builder::new().size(1).flag().peek().build();
    let mut c = Builder::new();
    c.size(2).flag().build();
}
";

fn project() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("cortex_refret_{}_{n}", std::process::id()));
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
fn chain_through_mut_ref_builder_methods() {
    // `.build()` after `&mut Builder` and `&mut Self` and `&Self` hops
    assert_eq!(goto_lines("flag().peek().build()", "build"), vec![11]);
    assert_eq!(goto_lines("size(1).flag()", "flag"), vec![8]);
}

#[test]
fn chain_on_a_let_bound_receiver() {
    assert_eq!(goto_lines("c.size(2).flag().build()", "build"), vec![11]);
}

#[test]
fn field_read_through_a_ref_returning_getter() {
    assert_eq!(goto_lines("self.cfg().trim", "trim"), vec![2]);
}
