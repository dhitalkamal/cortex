// a name reached through a module that only re-exports it with a glob
// (`pub use self::test_client::*;`) lands on the real definition.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

#[test]
fn a_named_import_follows_a_pub_glob_reexport() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod helpers;\npub mod ext;\n"),
        (
            "src/helpers/mod.rs",
            "mod client;\npub use self::client::*;\n",
        ),
        (
            "src/helpers/client.rs",
            "pub struct Client;\npub fn make() {}\n",
        ),
        (
            "src/ext.rs",
            "use crate::helpers::Client;\nfn f(_c: Client) { crate::helpers::make(); }\n",
        ),
    ]);
    assert_eq!(
        p.goto("src/ext.rs", "fn f(_c: |Client)"),
        vec![("src/helpers/client.rs".to_string(), 1)]
    );
}

#[test]
fn a_glob_of_a_glob_reaches_the_definition() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod helpers;\npub mod tests;\n"),
        (
            "src/helpers/mod.rs",
            "mod client;\npub use self::client::*;\n",
        ),
        ("src/helpers/client.rs", "pub struct Client;\n"),
        (
            "src/tests/mod.rs",
            "use crate::helpers::{self, *};\nfn f(_c: Client) {}\n",
        ),
    ]);
    assert_eq!(
        p.goto("src/tests/mod.rs", "fn f(_c: |Client)"),
        vec![("src/helpers/client.rs".to_string(), 1)]
    );
}

#[test]
fn a_private_glob_is_not_a_reexport() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod helpers;\npub mod ext;\n"),
        ("src/helpers/mod.rs", "mod client;\nuse self::client::*;\n"),
        ("src/helpers/client.rs", "pub struct Client;\n"),
        (
            "src/ext.rs",
            "use crate::helpers::Client;\nfn f(_c: Client) {}\n",
        ),
    ]);
    assert!(p
        .goto("src/ext.rs", "fn f(_c: |Client)")
        .iter()
        .all(|(path, _)| path != "src/helpers/client.rs"));
}

#[test]
fn use_super_glob_follows_the_parents_own_globs() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod helpers;\nmod tests;\n"),
        (
            "src/helpers/mod.rs",
            "mod client;\npub use self::client::*;\n",
        ),
        ("src/helpers/client.rs", "pub struct Client;\n"),
        ("src/tests/mod.rs", "use crate::helpers::*;\nmod nest;\n"),
        ("src/tests/nest.rs", "use super::*;\nfn f(_c: Client) {}\n"),
    ]);
    assert_eq!(
        p.goto("src/tests/nest.rs", "fn f(_c: |Client)"),
        vec![("src/helpers/client.rs".to_string(), 1)]
    );
}

#[test]
fn a_glob_in_an_inline_module_stays_in_that_module() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "pub mod errs;\nfn f() -> Result<u8, u8> { Ok(1) }\n\
mod tests {\n    use crate::errs::*;\n    fn g() -> Result<u8> { Ok(1) }\n}\n",
        ),
        (
            "src/errs.rs",
            "pub type Result<T> = std::result::Result<T, u8>;\n",
        ),
    ]);
    assert!(p.goto("src/lib.rs", "fn f() -> |Result<u8, u8>").is_empty());
    assert_eq!(
        p.goto("src/lib.rs", "fn g() -> |Result<u8>"),
        vec![("src/errs.rs".to_string(), 1)]
    );
}
