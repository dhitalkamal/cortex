// a crate root is the directory of its lib.rs or main.rs, whether or not it is
// called `src`: `crates/core/main.rs` makes `crates/core/haystack.rs` module
// `crate::haystack`, so paths through it count as uses of `mod haystack;`.
use cortex_core::index::Index;
use cortex_core::Engine;

fn module_uses(files: &[(&str, &str)], file: &str, name: &str) -> usize {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    let id = engine.id_of(file).unwrap();
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == name)
        .unwrap();
    Index::new(engine.graph()).resolve_all().use_count(&def)
}

const FILES: &[(&str, &str)] = &[
    (
        "crates/core/main.rs",
        "mod haystack;\nmod flags;\nmod idle;\nmod other;\nfn main() {}\n",
    ),
    ("crates/core/haystack.rs", "pub struct H;\n"),
    ("crates/core/idle.rs", "pub struct I;\n"),
    ("crates/core/flags/mod.rs", "pub mod defs;\n"),
    ("crates/core/flags/defs.rs", "pub struct D;\n"),
    (
        "crates/core/other.rs",
        "use crate::haystack::H;\nuse crate::flags::defs::D;\npub fn f(_h: H, _d: D) {}\n",
    ),
];

#[test]
fn modules_under_a_non_src_crate_root_resolve_crate_paths() {
    assert!(module_uses(FILES, "crates/core/main.rs", "haystack") >= 1);
    assert!(module_uses(FILES, "crates/core/main.rs", "flags") >= 1);
    assert!(module_uses(FILES, "crates/core/flags/mod.rs", "defs") >= 1);
}

#[test]
fn unreferenced_module_under_a_non_src_root_stays_at_zero() {
    assert_eq!(module_uses(FILES, "crates/core/main.rs", "idle"), 0);
}

#[test]
fn two_crates_keep_their_own_roots() {
    let files: &[(&str, &str)] = &[
        ("a/lib.rs", "pub mod x;\n"),
        ("a/x.rs", "pub struct A;\n"),
        ("b/src/lib.rs", "pub mod y;\npub mod z;\n"),
        ("b/src/y.rs", "pub struct Y;\n"),
        ("b/src/z.rs", "use crate::y::Y;\npub fn f(_y: Y) {}\n"),
    ];
    assert!(module_uses(files, "b/src/lib.rs", "y") >= 1);
    assert_eq!(module_uses(files, "a/lib.rs", "x"), 0);
}
