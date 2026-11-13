// a rust `mod x;` is used when a path goes through it: `use crate::x::T`,
// `x::f()`, `crate::a::x::f()`, or `use crate::x;`.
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
    Index::new(engine.graph()).resolve_all().usage_count(&def)
}

const FILES: &[(&str, &str)] = &[
    ("src/lib.rs", "mod dir;\nmod util;\nmod deep;\nmod idle;\nmod user;\n"),
    ("src/dir.rs", "pub struct Thing;\n"),
    ("src/util.rs", "pub fn f() {}\n"),
    ("src/deep.rs", "pub mod inner;\n"),
    ("src/deep/inner.rs", "pub fn g() {}\n"),
    ("src/idle.rs", "pub fn h() {}\n"),
    (
        "src/user.rs",
        "use crate::dir::Thing;\nuse crate::util;\npub fn run(_t: Thing) { crate::deep::inner::g(); util::f(); }\n",
    ),
];

#[test]
fn import_prefix_counts_as_a_module_use() {
    assert!(module_uses(FILES, "src/lib.rs", "dir") >= 1);
}

#[test]
fn imported_module_name_counts() {
    assert!(module_uses(FILES, "src/lib.rs", "util") >= 1);
}

#[test]
fn every_segment_of_a_qualified_path_counts() {
    assert!(module_uses(FILES, "src/lib.rs", "deep") >= 1);
    assert!(module_uses(FILES, "src/deep.rs", "inner") >= 1);
}

#[test]
fn unreferenced_module_stays_at_zero() {
    assert_eq!(module_uses(FILES, "src/lib.rs", "idle"), 0);
}
