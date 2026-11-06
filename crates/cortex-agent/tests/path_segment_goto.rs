// goto on a path segment that names a crate or a module lands on the file
// line 1, the way an editor jumps: `grep::x` -> crates/grep/src/lib.rs,
// `use crate::assets::*` -> src/assets.rs, `use m::{self, T}` then `m::T`.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

fn at(path: &str, line: usize) -> Vec<(String, usize)> {
    vec![(path.to_string(), line)]
}

#[test]
fn a_workspace_crate_name_goes_to_its_root() {
    let p = Proj::new(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        (
            "crates/my-core/Cargo.toml",
            "[package]\nname = \"my-core\"\n",
        ),
        ("crates/my-core/src/lib.rs", "pub mod ext;\n"),
        ("crates/my-core/src/ext.rs", "pub struct X;\n"),
        ("crates/app/Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "crates/app/src/main.rs",
            "use my_core::ext::X;\nfn f(_: my_core::ext::X) {}\nfn main() {}\n",
        ),
    ]);
    let m = "crates/app/src/main.rs";
    assert_eq!(
        p.goto(m, "use |my_core::ext::X"),
        at("crates/my-core/src/lib.rs", 1)
    );
    assert_eq!(
        p.goto(m, "_: |my_core::ext::X"),
        at("crates/my-core/src/lib.rs", 1)
    );
    // the next segment is the module, not the crate
    assert_eq!(
        p.goto(m, "use my_core::|ext::X"),
        at("crates/my-core/src/ext.rs", 1)
    );
}

#[test]
fn an_outside_crate_name_goes_nowhere() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/main.rs",
            "use serde::Serialize;\nfn main() { let _ = std::fs::read(\"x\"); }\n",
        ),
    ]);
    assert!(p.goto("src/main.rs", "use |serde::Serialize").is_empty());
    assert!(p.goto("src/main.rs", "= |std::fs::read").is_empty());
}

#[test]
fn the_module_before_a_use_glob_goes_to_its_file() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/main.rs",
            "mod assets;\nmod error;\nmod ctl;\nfn main() {}\n",
        ),
        ("src/assets.rs", "pub struct A;\n"),
        ("src/error.rs", "pub struct E;\n"),
        (
            "src/ctl.rs",
            "use crate::assets::*;\nuse crate::error::*;\nuse super::error::*;\n",
        ),
    ]);
    let c = "src/ctl.rs";
    assert_eq!(p.goto(c, "use crate::|assets::*"), at("src/assets.rs", 1));
    assert_eq!(p.goto(c, "use crate::|error::*"), at("src/error.rs", 1));
    assert_eq!(p.goto(c, "use super::|error::*"), at("src/error.rs", 1));
}

#[test]
fn use_self_in_a_group_names_the_module() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod mock;\n"),
        ("src/mock/mod.rs", "pub mod error;\npub mod future;\n"),
        ("src/mock/error.rs", "pub struct Closed;\npub type Error = u8;\n"),
        (
            "src/mock/future.rs",
            "use crate::mock::error::{self, Error};\nfn f() -> Error { let _ = error::Closed; 0 }\n",
        ),
    ]);
    let f = "src/mock/future.rs";
    assert_eq!(
        p.goto(f, "let _ = |error::Closed"),
        at("src/mock/error.rs", 1)
    );
    assert_eq!(p.goto(f, "error::|Closed;"), at("src/mock/error.rs", 1));
    assert_eq!(p.goto(f, "-> |Error"), at("src/mock/error.rs", 2));
}

#[test]
fn a_binary_target_in_the_package_does_not_share_the_libraries_modules() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod assets;\npub mod ctl;\n"),
        ("src/assets.rs", "pub struct A;\n"),
        ("src/ctl.rs", "use crate::assets::*;\n"),
        ("src/bin/app/main.rs", "mod assets;\nfn main() {}\n"),
        ("src/bin/app/assets.rs", "pub struct B;\n"),
    ]);
    assert_eq!(
        p.goto("src/ctl.rs", "use crate::|assets::*"),
        at("src/assets.rs", 1)
    );
}

#[test]
fn a_head_bound_to_an_outside_module_is_not_a_project_module() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod fmt;\n"),
        (
            "src/fmt/mod.rs",
            "use std::fmt::{self, Display};\nfn f(_: &dyn Display) -> fmt::Result { Ok(()) }\n",
        ),
    ]);
    assert!(p.goto("src/fmt/mod.rs", "-> |fmt::Result").is_empty());
}
