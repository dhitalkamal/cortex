// a crate model for rust workspaces, read from Cargo.toml. A path headed by
// a workspace crate's name (`my_core::routing::get`) resolves into that crate,
// and `crate::` stays inside the file's own crate: without a crate model every
// crate's `routing` module shares one key and paths leak across crates.
use cortex_core::{Engine, Symbol};

fn workspace(with_manifests: bool) -> Vec<(String, String)> {
    let mut files = vec![
        ("core/src/lib.rs", "pub mod routing;\n"),
        (
            "core/src/routing.rs",
            "pub fn get() {}\npub fn shared() {}\n",
        ),
        (
            "web/src/lib.rs",
            "pub mod routing;\n\
use my_core::routing::get;\n\
fn a() {\n\
\x20   get();\n\
\x20   my_core::routing::shared();\n\
\x20   crate::routing::shared();\n\
}\n",
        ),
        ("web/src/routing.rs", "pub fn shared() {}\n"),
        ("core/tests/it.rs", "fn t() { my_core::routing::get(); }\n"),
    ];
    if with_manifests {
        files.extend([
            ("Cargo.toml", "[workspace]\nmembers = [\"core\", \"web\"]\n"),
            ("core/Cargo.toml", "[package]\nname = \"my-core\"\nversion = \"0.1.0\"\n"),
            (
                "web/Cargo.toml",
                "[package]\nname = \"web\"\n\n[lib]\nname = \"webkit\"\n\n[dependencies]\nmy-core = { path = \"../core\" }\n",
            ),
        ]);
    }
    files
        .into_iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect()
}

fn load(with_manifests: bool) -> Engine {
    let mut e = Engine::new();
    e.load_files(workspace(with_manifests));
    e
}

/// files the reference at the n-th `needle` (offset into it) resolves to
fn targets(e: &Engine, path: &str, needle: &str, off: usize) -> Vec<String> {
    let f = e.id_of(path).unwrap();
    let src = e.text(f);
    let at = src.find(needle).unwrap_or_else(|| panic!("{needle}")) + off;
    let r: Symbol = e
        .graph()
        .symbol_at(f, at)
        .unwrap_or_else(|| panic!("no symbol at {needle}"))
        .clone();
    let mut out: Vec<String> = e
        .graph()
        .resolve(&r)
        .iter()
        .map(|d| e.path_of(d.file).unwrap())
        .collect();
    out.sort();
    out
}

#[test]
fn a_crate_name_head_resolves_into_that_crate() {
    let e = load(true);
    // `my-core` from [package], hyphen to underscore
    assert_eq!(
        targets(&e, "web/src/lib.rs", "my_core::routing::shared()", 18),
        vec!["core/src/routing.rs"]
    );
}

#[test]
fn an_import_through_a_crate_name_resolves() {
    let e = load(true);
    assert_eq!(
        targets(&e, "web/src/lib.rs", "get();", 0),
        vec!["core/src/routing.rs"]
    );
}

#[test]
fn crate_paths_stay_in_the_files_own_crate() {
    let e = load(true);
    // web's crate::routing::shared is web's, not core's same-named function
    assert_eq!(
        targets(&e, "web/src/lib.rs", "crate::routing::shared()", 16),
        vec!["web/src/routing.rs"]
    );
}

#[test]
fn an_integration_test_reaches_its_library_by_name() {
    let e = load(true);
    assert_eq!(
        targets(&e, "core/tests/it.rs", "my_core::routing::get()", 18),
        vec!["core/src/routing.rs"]
    );
}

#[test]
fn a_lib_name_overrides_the_package_name() {
    let mut files = workspace(true);
    files.push((
        "core/src/uses_web.rs".into(),
        "fn u() { webkit::routing::shared(); }\n".into(),
    ));
    let mut e = Engine::new();
    e.load_files(files);
    assert_eq!(
        targets(&e, "core/src/uses_web.rs", "webkit::routing::shared()", 17),
        vec!["web/src/routing.rs"]
    );
}

#[test]
fn without_manifests_crate_paths_behave_as_before() {
    let e = load(false);
    // no crate model: crate::routing::shared still resolves (to whatever the
    // flat module tree offers), never to nothing
    assert!(!targets(&e, "web/src/lib.rs", "crate::routing::shared()", 16).is_empty());
}

// axum-extra's tests: `use axum::{routing::get, Router};` inside an inline
// `mod tests` of another crate passes through axum's `routing` module
#[test]
fn a_use_list_through_another_crate_is_a_use_of_its_module() {
    let mut files = workspace(true);
    files.push((
        "web/src/extra.rs".into(),
        "#[cfg(test)]\nmod tests {\n    use my_core::{routing::get, routing::shared};\n}\n".into(),
    ));
    let mut e = Engine::new();
    e.load_files(files);
    let lib = e.id_of("core/src/lib.rs").unwrap();
    let decl = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == lib && d.name == "routing")
        .unwrap();
    let users: Vec<String> = e
        .graph()
        .usages(&decl)
        .iter()
        .chain(e.graph().importers(&decl).iter())
        .map(|u| e.path_of(u.file).unwrap())
        .collect();
    let index_users = cortex_core::index::Index::new(e.graph())
        .resolve_all()
        .usages_of(&decl)
        .iter()
        .map(|u| e.path_of(u.file).unwrap())
        .collect::<Vec<_>>();
    assert!(
        index_users.iter().any(|p| p == "web/src/extra.rs"),
        "graph: {users:?} index: {index_users:?}"
    );
    // web's own `crate::routing::shared()` line never counts for core's module
    let resolution = cortex_core::index::Index::new(e.graph()).resolve_all();
    let lines: Vec<String> = resolution
        .usages_of(&decl)
        .iter()
        .map(|u| {
            e.line_of(u.file, u.start_byte)
                .unwrap()
                .2
                .trim()
                .to_string()
        })
        .collect();
    assert!(
        !lines.iter().any(|l| l.starts_with("crate::routing")),
        "{lines:?}"
    );
}

// cross-crate imports keep the binding and diagnostics of external imports:
// axum imports axum-core's `#[macro_export]` macros under an alias, and
// renames types (`Body as AxumBody`); none of that may turn into an unused
// import or an unresolved name
#[test]
fn cross_crate_imports_bring_no_false_diagnostics() {
    let mut files = workspace(true);
    files.push((
        "core/src/macros.rs".into(),
        "#[macro_export]\nmacro_rules! __mac { () => {} }\n".into(),
    ));
    files.push(("core/src/model.rs".into(), "pub struct Config;\n".into()));
    files.retain(|(p, _)| p != "core/src/lib.rs");
    files.push((
        "core/src/lib.rs".into(),
        "pub mod routing;\nmod macros;\npub mod model;\n".into(),
    ));
    files.push((
        "web/src/cross.rs".into(),
        "use my_core::{__mac as mac};\nuse my_core::model::Config as Cfg;\npub fn f(_c: Cfg) { mac!(); }\n".into(),
    ));
    let mut e = Engine::new();
    e.load_files(files);
    let cross = e.id_of("web/src/cross.rs").unwrap();
    let d: Vec<String> = e
        .diagnostics()
        .into_iter()
        .filter(|d| d.file == cross)
        .map(|d| d.message)
        .collect();
    assert!(d.is_empty(), "{d:?}");
}

// axum-core: `use crate::__define_rejection as define_rejection;` names a
// `#[macro_export]` macro, which lives at the crate root. An alias cannot be
// followed by name, so it binds locally; a truly unused alias still reports.
#[test]
fn a_used_alias_of_a_crate_root_macro_is_not_unused() {
    let mut files = workspace(true);
    files.retain(|(p, _)| p != "core/src/lib.rs");
    files.push((
        "core/src/lib.rs".into(),
        "pub mod routing;\n#[macro_use]\nmod macros;\npub mod other;\n".into(),
    ));
    files.push((
        "core/src/macros.rs".into(),
        "#[macro_export]\nmacro_rules! __mac { () => {} }\n".into(),
    ));
    files.push((
        "core/src/other.rs".into(),
        "use crate::__mac as mac;\nuse crate::routing::get as fetch;\nmac!();\n".into(),
    ));
    let mut e = Engine::new();
    e.load_files(files);
    let other = e.id_of("core/src/other.rs").unwrap();
    let d: Vec<String> = e
        .diagnostics()
        .into_iter()
        .filter(|d| d.file == other)
        .map(|d| d.message)
        .collect();
    assert!(!d.iter().any(|m| m.contains("`mac`")), "{d:?}");
    assert!(
        d.iter().any(|m| m == "unused import `fetch`"),
        "a dead alias still reports: {d:?}"
    );
}
