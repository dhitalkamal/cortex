// find-usages of a trait method lists the calls that reach it through a
// generic bound as exact uses (not "maybe"), the way goto does, and rename
// sees them. A same-named method of another type or trait stays out.
use std::fs;
use std::path::PathBuf;

use cortex_agent::Agent;

const TR: &str = "pub trait Layer<S> {\n    fn layer(&self, s: S);\n}\n";
const OTHER: &str = "pub struct Thing;\nimpl Thing {\n    pub fn layer(&self, s: u8) {}\n}\n\
pub fn go(t: Thing) {\n    t.layer(9);\n}\n";
const USER: &str = "use crate::tr::Layer;\n\
pub struct Stack<Inner> {\n    inner: Inner,\n}\n\
impl<S, Inner> Layer<S> for Stack<Inner>\nwhere\n    Inner: Layer<S>,\n{\n\
\x20   fn layer(&self, s: S) {\n        self.inner.layer(s);\n    }\n}\n\
pub fn param<L: Layer<u8>>(l: L) {\n    l.layer(1);\n}\n\
pub fn unbound<L>(l: L) {\n    l.layer(5);\n}\n\
impl<S, A, B> Layer<S> for (A, B)\nwhere\n    A: Layer<S>,\n    B: Layer<S>,\n{\n\
\x20   fn layer(&self, s: S) {\n        let (a, b) = self;\n        a.layer(s);\n        (b, b).layer(s);\n    }\n}\n";

fn root() -> PathBuf {
    let root = std::env::temp_dir().join(format!("cortex_bound_usages_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod tr;\npub mod other;\npub mod user;\n"),
        ("src/tr.rs", TR),
        ("src/other.rs", OTHER),
        ("src/user.rs", USER),
    ] {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    root
}

#[test]
fn calls_through_bounds_are_exact_uses() {
    let root = root();
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let tr = a.id_of(root.join("src/tr.rs").to_str().unwrap()).unwrap();
    let at = TR.find("layer").unwrap();
    let mut got: Vec<(String, Option<&'static str>)> = a
        .find_usages(tr, at)
        .into_iter()
        .filter(|l| l.path.ends_with("user.rs") || l.path.ends_with("other.rs"))
        .map(|l| (l.snippet.trim().to_string(), l.kind))
        .collect();
    got.sort();
    let _ = fs::remove_dir_all(&root);
    let exact = |s: &str| (s.to_string(), None);
    // `l.layer(5)` has no bound, `t.layer(9)` is Thing's own method
    assert!(got.contains(&exact("self.inner.layer(s);")), "{got:?}");
    assert!(got.contains(&exact("l.layer(1);")), "{got:?}");
    assert!(got.contains(&exact("a.layer(s);")), "{got:?}");
    assert!(!got.contains(&exact("l.layer(5);")), "{got:?}");
    assert!(!got.contains(&exact("t.layer(9);")), "{got:?}");
    assert!(!got.contains(&exact("(b, b).layer(s);")), "{got:?}");
}
