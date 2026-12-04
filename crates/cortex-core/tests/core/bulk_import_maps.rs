//! `importers_map` and `possible_usages_map` build, in one pass, what
//! `importers_in` and `possible_usages_in` answer one definition at a time.
//! Each test checks every definition of a small multi-file fixture against the
//! per-definition query, and the sanity tests prove the fixtures are not
//! trivially empty.
use cortex_core::index::Index;
use cortex_core::{Engine, FileId, Symbol};
use std::collections::HashMap;

type Bulk = HashMap<(FileId, usize), Vec<Symbol>>;
type Pairs = Vec<(String, Vec<Symbol>, Vec<Symbol>)>;

fn engine(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
}

/// (definition name, per-definition answer, bulk map answer) for every definition
fn importers_pairs(engine: &Engine) -> Pairs {
    let graph = engine.graph();
    let index = Index::new(graph);
    let map: Bulk = graph.importers_map(&index);
    graph
        .definitions()
        .iter()
        .map(|def| {
            let one = graph.importers_in(&index, def);
            let bulk = map
                .get(&(def.file, def.start_byte))
                .cloned()
                .unwrap_or_default();
            (def.name.clone(), one, bulk)
        })
        .collect()
}

fn usages_pairs(engine: &Engine) -> Pairs {
    let graph = engine.graph();
    let index = Index::new(graph);
    let map: Bulk = graph.possible_usages_map(&index);
    graph
        .definitions()
        .iter()
        .map(|def| {
            let one = graph.possible_usages_in(&index, def);
            let bulk = map
                .get(&(def.file, def.start_byte))
                .cloned()
                .unwrap_or_default();
            (def.name.clone(), one, bulk)
        })
        .collect()
}

fn assert_importers_agree(engine: &Engine) {
    let pairs = importers_pairs(engine);
    assert!(!pairs.is_empty());
    for (name, one, bulk) in &pairs {
        assert_eq!(one, bulk, "importers differ for `{name}`");
    }
    assert!(
        pairs.iter().any(|(_, one, _)| !one.is_empty()),
        "fixture has no definition with importers"
    );
}

fn assert_usages_agree(engine: &Engine) {
    for (name, one, bulk) in usages_pairs(engine) {
        assert_eq!(one, bulk, "possible usages differ for `{name}`");
    }
}

fn rust_crate() -> Engine {
    engine(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "pub mod a;\npub mod b;\nmod c;\npub use crate::a::Alpha;\npub use c::Gamma;\n",
        ),
        (
            "src/a.rs",
            "pub struct Alpha;\npub struct Beta;\npub fn helper() -> u32 { 1 }\n",
        ),
        (
            "src/b.rs",
            "pub fn helper() -> u32 { 2 }\npub fn other() {}\n",
        ),
        ("src/c.rs", "pub struct Gamma;\n"),
        (
            "src/user.rs",
            "use crate::a::{Alpha, Beta as Bee};\nuse crate::b::helper;\nuse crate::Gamma;\n\
             pub fn go(_: Alpha, _: Bee, _: Gamma) -> u32 { helper() }\n",
        ),
        (
            "src/second.rs",
            "use crate::a::helper;\nuse crate::b::other;\n\
             pub fn run() -> u32 { other(); helper() }\n",
        ),
    ])
}

fn python_package() -> Engine {
    engine(&[
        (
            "pkg/__init__.py",
            "from .m import x\nfrom .n import x as nx\n",
        ),
        (
            "pkg/m.py",
            "def x():\n    return 1\n\ndef shared():\n    return 2\n",
        ),
        (
            "pkg/n.py",
            "def x():\n    return 3\n\ndef shared():\n    return 4\n",
        ),
        (
            "pkg/use.py",
            "from .m import x\nfrom .n import x as y\nfrom . import shared\n\n\
             def f():\n    return x() + y()\n",
        ),
        (
            "pkg/other.py",
            "from .m import shared\nfrom .n import shared as s2\n\n\
             def g():\n    return shared() + s2()\n",
        ),
    ])
}

fn typescript_project() -> Engine {
    engine(&[
        (
            "b.ts",
            "export function a() { return 1; }\nexport function z() { return 2; }\n",
        ),
        (
            "c.ts",
            "export function a() { return 3; }\nexport default function main() { return 4; }\n",
        ),
        (
            "re.ts",
            "export { a } from './b';\nexport { z as zed } from './b';\n",
        ),
        (
            "app.ts",
            "import { a, z as zz } from './b';\nimport main from './c';\n\
             import { a as ca } from './c';\n\
             export function run() { return a() + zz() + main() + ca(); }\n",
        ),
        (
            "app2.ts",
            "import { a } from './re';\nexport function run2() { return a(); }\n",
        ),
    ])
}

fn unknown_receiver_rust() -> Engine {
    engine(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "pub struct One;\npub struct Two;\n\
             impl One { pub fn run(&self) {} }\n\
             impl Two { pub fn run(&self) {} }\n\
             pub fn f(x: Unknown) { x.run() }\n",
        ),
    ])
}

fn unknown_receiver_python() -> Engine {
    engine(&[
        (
            "m.py",
            "class One:\n    def run(self):\n        pass\n\n\
             class Two:\n    def run(self):\n        pass\n\n\
             def f(x):\n    x.run()\n",
        ),
        ("n.py", "def g(y):\n    y.run()\n"),
    ])
}

#[test]
fn rust_importers_map_agrees_with_importers_in_for_every_definition() {
    assert_importers_agree(&rust_crate());
}

#[test]
fn python_importers_map_agrees_with_importers_in_for_every_definition() {
    assert_importers_agree(&python_package());
}

#[test]
fn typescript_importers_map_agrees_with_importers_in_for_every_definition() {
    assert_importers_agree(&typescript_project());
}

#[test]
fn rust_possible_usages_map_agrees_with_possible_usages_in_for_every_definition() {
    assert_usages_agree(&unknown_receiver_rust());
}

#[test]
fn python_possible_usages_map_agrees_with_possible_usages_in_for_every_definition() {
    assert_usages_agree(&unknown_receiver_python());
}

#[test]
fn possible_usages_map_agrees_on_the_import_fixtures_too() {
    for e in [rust_crate(), python_package(), typescript_project()] {
        assert_usages_agree(&e);
    }
}

#[test]
fn unknown_receiver_fixtures_have_non_empty_possible_usages() {
    let rust = usages_pairs(&unknown_receiver_rust());
    let python = usages_pairs(&unknown_receiver_python());
    assert!(
        rust.iter()
            .chain(python.iter())
            .any(|(_, one, _)| !one.is_empty()),
        "no fixture definition has possible usages"
    );
}
