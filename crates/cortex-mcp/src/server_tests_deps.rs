// tests for the compact text output of the dependencies tool.
use super::*;

fn root() -> String {
    format!("{}/fixtures/deps", env!("CARGO_MANIFEST_DIR"))
}

// dispatch dependencies for a project-relative file of the deps fixture
fn deps_of(file: &str) -> String {
    let root = root();
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let path = format!("{root}/{file}");
    server
        .dispatch("dependencies", &json!({ "path": path }))
        .unwrap()
}

#[test]
fn both_lists_non_empty_are_relative_paths_under_headers() {
    // mid.rs imports base.rs and is imported by top.rs
    assert_eq!(
        deps_of("src/mid.rs"),
        "depends on:\nsrc/base.rs\nused by:\nsrc/top.rs"
    );
}

#[test]
fn empty_depends_on_shows_none() {
    // base.rs imports nothing
    assert_eq!(
        deps_of("src/base.rs"),
        "depends on:\nnone\nused by:\nsrc/mid.rs"
    );
}

#[test]
fn empty_used_by_shows_none() {
    // top.rs is imported by nothing
    assert_eq!(
        deps_of("src/top.rs"),
        "depends on:\nsrc/mid.rs\nused by:\nnone"
    );
}
