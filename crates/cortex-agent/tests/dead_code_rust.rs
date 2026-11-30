// dead code in rust: defs no entry point reaches, chains of dead defs, files
// nobody declares, and the public api of a lib crate.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn bin_crate_reports_unused_fn_chain_and_unreferenced_file() {
    let p = DeadProj::new(&[
        ("Cargo.toml", "[package]\nname = \"pk\"\n"),
        (
            "src/main.rs",
            "fn a() {}\nfn b() {\n    c();\n}\nfn c() {}\nfn main() {\n    a();\n}\n",
        ),
        ("src/orphan.rs", "fn lonely() {}\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead("src/main.rs", 2, "def", "b", "exact", "src/main.rs:2"),
            dead("src/main.rs", 5, "def", "c", "possible", "src/main.rs:3"),
            dead(
                "src/orphan.rs",
                1,
                "def",
                "lonely",
                "exact",
                "src/orphan.rs:1"
            ),
            dead(
                "src/orphan.rs",
                1,
                "file",
                "orphan.rs",
                "exact",
                "src/orphan.rs:1"
            ),
        ]
    );
}

#[test]
fn lib_crate_public_api_and_tests_are_never_reported() {
    let p = DeadProj::new(&[
        ("Cargo.toml", "[package]\nname = \"pk\"\n"),
        (
            "src/lib.rs",
            "pub mod util;\n\npub fn api() {\n    helper();\n}\nfn helper() {}\nfn unused_private() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn works() {}\n}\n",
        ),
        ("src/util.rs", "pub fn exposed() {}\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "src/lib.rs",
            7,
            "def",
            "unused_private",
            "exact",
            "src/lib.rs:7"
        )]
    );
}

#[test]
fn fully_used_bin_crate_has_no_findings() {
    let p = DeadProj::new(&[
        ("Cargo.toml", "[package]\nname = \"pk\"\n"),
        (
            "src/main.rs",
            "mod util;\nfn main() {\n    util::go();\n}\n",
        ),
        ("src/util.rs", "pub fn go() {}\n"),
    ]);
    assert_eq!(p.rows(), vec![]);
}
