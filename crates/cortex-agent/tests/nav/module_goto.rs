// goto-definition on a module name lands in the module's file, the way an
// editor jumps: `use crate::exec::Cmd` -> src/exec/mod.rs, not `mod exec;`.
// An inline `mod x { .. }` has no file of its own and keeps its declaration.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

fn project() -> PathBuf {
    let root = std::env::temp_dir().join(format!("cortex_modgoto_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/main.rs", "mod exec;\nmod config;\nmod inline { pub fn f() {} }\nuse crate::exec::Cmd;\nuse crate::config::Config;\nfn main() { inline::f(); }\n"),
        ("src/exec/mod.rs", "pub struct Cmd;\n"),
        ("src/config.rs", "pub struct Config;\n"),
    ] {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    root
}

fn goto(a: &Agent, root: &Path, needle: &str, off: usize) -> Vec<(String, usize)> {
    let main = root.join("src/main.rs");
    let f = a.id_of(main.to_str().unwrap()).unwrap();
    let src = fs::read_to_string(&main).unwrap();
    let at = src.find(needle).unwrap() + off;
    a.goto_definition(f, at)
        .into_iter()
        .map(|l| {
            (
                l.path
                    .rsplit_once(root.file_name().unwrap().to_str().unwrap())
                    .unwrap()
                    .1
                    .to_string(),
                l.line,
            )
        })
        .collect()
}

#[test]
fn a_module_segment_goes_to_the_modules_file() {
    let root = project();
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    assert_eq!(
        goto(&a, &root, "crate::exec::Cmd", 7),
        vec![("/src/exec/mod.rs".into(), 1)]
    );
    assert_eq!(
        goto(&a, &root, "crate::config::Config", 7),
        vec![("/src/config.rs".into(), 1)]
    );
    // an inline module keeps its declaration
    assert_eq!(
        goto(&a, &root, "inline::f()", 0),
        vec![("/src/main.rs".into(), 3)]
    );
    let _ = fs::remove_dir_all(&root);
}
