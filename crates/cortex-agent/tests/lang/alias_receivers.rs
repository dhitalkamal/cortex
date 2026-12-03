// a receiver typed by a project type alias reaches the alias's target type,
// never a same-named struct elsewhere (just: `Assignment` is an alias of
// `Binding<Expression>`, and a test file declares an unrelated `Assignment`).
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

const MAIN: &str = "\
pub struct Binding<'a, T> { pub eager: bool, pub value: &'a T }
pub type Assignment<'a> = Binding<'a, u8>;

pub fn read(a: &Assignment<'_>) -> bool { a.eager }
";

const OTHER: &str = "\
pub struct Assignment { pub eager: bool }
";

fn project() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("cortex_alias_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", MAIN),
        ("src/other.rs", OTHER),
    ] {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    root
}

/// goto at the field read `word` inside `needle`, as (file name, line)
fn goto(needle: &str, word: &str) -> Vec<(String, usize)> {
    let root = project();
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let lib = root.join("src/lib.rs");
    let f = a.id_of(lib.to_str().unwrap()).unwrap();
    let at = MAIN.find(needle).unwrap() + needle.find(word).unwrap();
    a.goto_definition(f, at)
        .into_iter()
        .map(|l| (l.path.rsplit('/').next().unwrap().to_string(), l.line))
        .collect()
}

#[test]
fn alias_receiver_reaches_the_target_type() {
    assert_eq!(goto("a.eager", "eager"), vec![("lib.rs".to_string(), 1)]);
}
