// a name imported from outside the workspace never resolves to a project
// item that happens to share its name, and a glob of an outside enum is not
// an answer for the variant it brings in.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

#[test]
fn an_outside_import_wins_over_a_same_named_project_item() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod theme;\npub mod ctl;\n"),
        (
            "src/theme.rs",
            "pub mod env { pub const A: u8 = 1; }\npub struct Signal;\n",
        ),
        (
            "src/ctl.rs",
            "use nix::sys::signal::Signal;\nuse std::env;\n\
fn f(_s: Signal) { let _ = env::var(\"X\"); }\n",
        ),
    ]);
    assert_eq!(
        p.goto("src/ctl.rs", "fn f(_s: |Signal)"),
        vec![("src/ctl.rs".to_string(), 1)]
    );
    assert_eq!(
        p.goto("src/ctl.rs", "let _ = |env::var"),
        vec![("src/ctl.rs".to_string(), 2)]
    );
}

#[test]
fn a_project_import_still_follows() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod theme;\npub mod ctl;\n"),
        ("src/theme.rs", "pub struct Signal;\n"),
        (
            "src/ctl.rs",
            "use crate::theme::Signal;\nfn f(_s: Signal) {}\n",
        ),
    ]);
    assert_eq!(
        p.goto("src/ctl.rs", "fn f(_s: |Signal)"),
        vec![("src/theme.rs".to_string(), 1)]
    );
}

#[test]
fn a_glob_of_an_outside_enum_gives_no_definition() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/main.rs",
            "use camino::Utf8Component;\n\
fn f(c: Utf8Component) -> bool {\n    use Utf8Component::*;\n    matches!(c, ParentDir)\n}\nfn main() {}\n",
        ),
    ]);
    assert!(p.goto("src/main.rs", "matches!(c, |ParentDir)").is_empty());
}

#[test]
fn a_module_declared_in_the_file_is_not_an_outside_crate() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "tests/it.rs",
            "mod utils;\nuse utils::command::run;\nfn t() { run(); }\n",
        ),
        ("tests/utils/mod.rs", "pub mod command;\n"),
        ("tests/utils/command.rs", "pub fn run() {}\n"),
    ]);
    assert_eq!(
        p.goto("tests/it.rs", "fn t() { |run()"),
        vec![("tests/utils/command.rs".to_string(), 1)]
    );
}

#[test]
fn use_self_of_an_outside_module_gives_no_definition() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/main.rs",
            "use std::io::{self, Read};\nfn main() { let _ = io::stdin(); }\n",
        ),
    ]);
    assert!(p.goto("src/main.rs", "let _ = |io::stdin").is_empty());
}
