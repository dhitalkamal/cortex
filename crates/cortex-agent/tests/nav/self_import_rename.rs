// `use a::b::{self}` records an import named `b` whose range spells `self`.
// Rename collects imports by name, so it must never rewrite that keyword.
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

#[test]
fn renaming_a_same_named_item_keeps_the_self_import() {
    static N: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "cortex_selfimport_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "mod error;\nmod report;\nuse crate::error::{self, Closed};\npub fn f() -> error::Closed { Closed }\n",
        ),
        ("src/error.rs", "pub struct Closed;\n"),
        ("src/report.rs", "pub fn error() {}\npub fn g() { error() }\n"),
    ] {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let report = root.join("src/report.rs");
    let f = a.id_of(report.to_str().unwrap()).unwrap();
    let src = fs::read_to_string(&report).unwrap();
    a.rename(f, src.find("error()").unwrap(), "fail");
    let lib = root.join("src/lib.rs");
    let lib_id = a.id_of(lib.to_str().unwrap()).unwrap();
    let after = a.source(lib_id);
    assert!(after.contains("{self, Closed}"), "{after}");
    assert!(a.source(f).contains("pub fn fail()"), "{}", a.source(f));
    let _ = fs::remove_dir_all(&root);
}
