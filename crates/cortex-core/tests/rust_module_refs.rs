// module names inside paths are uses of their `mod` declaration:
// `my_core::routing::shared()`, `use my_core::routing::get;` and
// `use my_core::{routing::get}` all pass through core's `routing`. Inner path
// segments are quiet references: never reported unresolved (`std::fs::read`).
use cortex_core::{Engine, Symbol, SymbolKind};

fn engine() -> Engine {
    let files = [
        ("core/Cargo.toml", "[package]\nname = \"my-core\"\n"),
        ("core/src/lib.rs", "pub mod routing;\npub mod model;\n"),
        ("core/src/routing.rs", "pub fn get() {}\npub fn shared() {}\n"),
        ("core/src/model.rs", "pub struct Config;\nimpl Config { pub fn new() -> Self { Config } }\n"),
        ("web/Cargo.toml", "[package]\nname = \"web\"\n"),
        ("web/src/lib.rs", "pub mod routing;\nmod expr;\nmod uses;\nmod list;\n"),
        ("web/src/routing.rs", "pub fn shared() {}\n"),
        (
            "web/src/expr.rs",
            "fn a() {\n    my_core::routing::shared();\n    let _ = my_core::model::Config::new();\n    let _ = std::fs::read(\"x\");\n}\n",
        ),
        ("web/src/uses.rs", "use my_core::routing::get;\nfn b() { get(); }\n"),
        ("web/src/list.rs", "use my_core::{routing::shared, model::Config};\nfn c() { shared(); let _ = Config; }\n"),
    ];
    let mut e = Engine::new();
    e.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    e
}

fn def_in(e: &Engine, path: &str, name: &str, kind: SymbolKind) -> Symbol {
    let f = e.id_of(path).unwrap();
    e.graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == f && d.name == name && d.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} {name} in {path}"))
}

fn use_lines(e: &Engine, d: &Symbol) -> Vec<String> {
    e.graph()
        .usages(d)
        .iter()
        .map(|u| {
            format!(
                "{}: {}",
                e.path_of(u.file).unwrap(),
                e.line_of(u.file, u.start_byte).unwrap().2.trim()
            )
        })
        .collect()
}

#[test]
fn a_module_segment_in_an_expression_path_is_a_use() {
    let e = engine();
    let lines = use_lines(
        &e,
        &def_in(&e, "core/src/lib.rs", "routing", SymbolKind::Module),
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("web/src/expr.rs: my_core::routing::shared")),
        "{lines:?}"
    );
}

#[test]
fn a_module_segment_in_a_use_path_is_a_use() {
    let e = engine();
    let lines = use_lines(
        &e,
        &def_in(&e, "core/src/lib.rs", "routing", SymbolKind::Module),
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("web/src/uses.rs: use my_core::routing::get")),
        "{lines:?}"
    );
}

#[test]
fn a_use_list_head_takes_the_lists_prefix() {
    let e = engine();
    // `use my_core::{routing::shared, ..}` goes through core's routing ...
    let core = use_lines(
        &e,
        &def_in(&e, "core/src/lib.rs", "routing", SymbolKind::Module),
    );
    assert!(
        core.iter().any(|l| l.starts_with("web/src/list.rs")),
        "{core:?}"
    );
    // ... and not through web's own routing module of the same name
    let web = use_lines(
        &e,
        &def_in(&e, "web/src/lib.rs", "routing", SymbolKind::Module),
    );
    assert!(
        !web.iter().any(|l| l.starts_with("web/src/list.rs")),
        "{web:?}"
    );
}

#[test]
fn a_type_segment_inside_a_path_is_a_use_of_the_type() {
    let e = engine();
    let lines = use_lines(
        &e,
        &def_in(&e, "core/src/model.rs", "Config", SymbolKind::Struct),
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("my_core::model::Config::new()")),
        "{lines:?}"
    );
}

#[test]
fn unresolvable_segments_stay_quiet() {
    let e = engine();
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("unresolved")), "{d:?}");
}

fn with(extra: &str) -> Engine {
    let mut e = engine();
    let mut files: Vec<(String, String)> = vec![];
    files.push(("web/src/group.rs".into(), extra.into()));
    e.load_files(files);
    e
}

fn core_routing_users(e: &Engine) -> Vec<String> {
    use_lines(
        e,
        &def_in(e, "core/src/lib.rs", "routing", SymbolKind::Module),
    )
}

// axum: `use axum::{routing::{get, post}, ..}`, the module is a group's path
#[test]
fn a_nested_group_head_takes_the_outer_prefix() {
    let e = with("use my_core::{routing::{get, shared}, model::Config};\n");
    let users = core_routing_users(&e);
    assert!(
        users.iter().any(|l| l.starts_with("web/src/group.rs")),
        "{users:?}"
    );
}

// `use axum::routing::{get, post};`: the module is the last name of a group's path
#[test]
fn the_last_name_of_a_group_path_is_a_use() {
    let e = with("use my_core::routing::{get, shared};\n");
    let users = core_routing_users(&e);
    assert!(
        users.iter().any(|l| l.starts_with("web/src/group.rs")),
        "{users:?}"
    );
}

// a group path is never prefixed by itself: `use crate::routing::{shared}` in
// web is web's routing, not some `routing::routing`
#[test]
fn a_group_path_is_not_its_own_prefix() {
    let e = with("use crate::routing::{shared};\n");
    let web = use_lines(
        &e,
        &def_in(&e, "web/src/lib.rs", "routing", SymbolKind::Module),
    );
    assert!(
        web.iter().any(|l| l.starts_with("web/src/group.rs")),
        "{web:?}"
    );
    assert!(!core_routing_users(&e)
        .iter()
        .any(|l| l.starts_with("web/src/group.rs")));
}
