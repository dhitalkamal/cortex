// a package with a library and a binary target can declare same-named
// modules in both (bat has src/input.rs and src/bin/bat/input.rs). Both
// targets key under one crate, so goto on a module used to list both files.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

fn proj() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"pk\"\n"),
        (
            "src/lib.rs",
            "pub mod assets;\npub mod input;\nmod printer;\n",
        ),
        ("src/input.rs", "pub struct Input;\n"),
        (
            "src/assets.rs",
            "use crate::input::Input;\npub struct Assets;\n",
        ),
        (
            "src/bin/pk/main.rs",
            "mod assets;\nmod input;\nfn main() {}\n",
        ),
        ("src/bin/pk/input.rs", "pub struct Bin;\n"),
        // bat's pretty_printer.rs: a group import of the module, then paths
        // through it
        (
            "src/printer.rs",
            "use crate::{assets, input};\nfn f(_: input::Input) {}\n",
        ),
        ("src/bin/pk/assets.rs", "use pk::assets::Assets;\n"),
    ])
}

fn at(path: &str) -> Vec<(String, usize)> {
    vec![(path.to_string(), 1)]
}

#[test]
fn a_crate_path_in_the_library_stays_in_the_library() {
    assert_eq!(
        proj().goto("src/assets.rs", "crate::in|put"),
        at("src/input.rs")
    );
}

#[test]
fn the_library_named_from_the_binary_is_the_library_module() {
    assert_eq!(
        proj().goto("src/bin/pk/assets.rs", "pk::ass|ets"),
        at("src/assets.rs")
    );
}

#[test]
fn a_mod_item_in_the_binary_is_the_binary_file() {
    assert_eq!(
        proj().goto("src/bin/pk/main.rs", "mod in|put"),
        at("src/bin/pk/input.rs")
    );
}

#[test]
fn a_mod_item_in_the_library_is_the_library_file() {
    assert_eq!(
        proj().goto("src/lib.rs", "pub mod in|put"),
        at("src/input.rs")
    );
}

#[test]
fn a_path_through_a_group_import_stays_in_the_library() {
    assert_eq!(
        proj().goto("src/printer.rs", "_: in|put::Input"),
        at("src/input.rs")
    );
}
