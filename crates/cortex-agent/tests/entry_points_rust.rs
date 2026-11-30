// entry points in rust: fn main of cargo bin targets, #[test] fns and
// #[tokio::main]. a fn main in a lib file is just a function.
#[path = "common/entry.rs"]
mod entry;

use entry::{row, EpProj};

const CARGO: (&str, &str) = ("Cargo.toml", "[package]\nname = \"pk\"\n");

#[test]
fn rust_bin_mains_tests_and_tokio_main_are_entry_points() {
    let p = EpProj::new(&[
        CARGO,
        ("src/main.rs", "fn main() {}\n"),
        ("src/bin/tool.rs", "use std::io;\n\nfn main() {}\n"),
        ("src/bin/svc.rs", "#[tokio::main]\nasync fn main() {}\n"),
        (
            "src/lib.rs",
            "pub fn main() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds_numbers() {}\n\n    fn helper() {}\n}\n",
        ),
        ("src/server.rs", "#[tokio::main]\nasync fn serve() {}\n"),
        ("tests/it.rs", "#[test]\nfn integration() {}\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("src/bin/svc.rs", 2, "main", "main"),
            row("src/bin/tool.rs", 3, "main", "main"),
            row("src/lib.rs", 6, "test", "adds_numbers"),
            row("src/main.rs", 1, "main", "main"),
            row("src/server.rs", 2, "main", "serve"),
            row("tests/it.rs", 2, "test", "integration"),
        ]
    );
}

#[test]
fn main_in_a_lib_file_is_not_an_entry_point() {
    let p = EpProj::new(&[
        CARGO,
        ("src/lib.rs", "pub mod util;\npub fn main() {}\n"),
        ("src/util.rs", "pub fn main() {}\n"),
    ]);
    assert_eq!(p.rows(), vec![]);
}

#[test]
fn rust_reasons_name_the_fact_they_came_from() {
    let p = EpProj::new(&[
        CARGO,
        ("src/main.rs", "fn main() {}\n"),
        ("src/lib.rs", "#[test]\nfn a_test() {}\n"),
    ]);
    assert!(p.reason_of("main", "main").contains("main"));
    assert!(p.reason_of("test", "a_test").contains("#[test]"));
}
