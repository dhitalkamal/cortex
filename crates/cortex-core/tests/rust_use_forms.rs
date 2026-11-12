// rust use declarations bind their names in every syntactic form: nested
// groups, renames, grouped renames, self.
use cortex_core::Engine;

fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("src/main.rs", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn nested_use_group_binds_names() {
    let msgs = messages(
        "use axum::{response::{IntoResponse, Response}, routing::get};\n\
         pub fn a() -> Response { get(1); 2.into_response() }\n\
         pub fn b<T: IntoResponse>(_t: T) {}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn leaf_path_in_group_binds_last_segment() {
    let msgs = messages(
        "use axum::{routing::get, extract::State};\n\
         pub fn a(_s: State) { get(1); }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn renamed_imports_bind_the_alias() {
    let msgs = messages(
        "use std::collections::HashMap as Map;\n\
         use foo::{Bar as Baz, qux::Quux as Q};\n\
         pub fn a(_m: Map<u8, u8>, _b: Baz, _q: Q) {}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unused_nested_import_is_still_reported() {
    let msgs = messages(
        "use axum::{response::{IntoResponse, Response}, routing::get};\n\
         pub fn a() -> Response { todo!() }\n",
    );
    assert!(
        msgs.iter().any(|m| m.contains("unused import `get`")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter()
            .any(|m| m.contains("unused import `IntoResponse`")),
        "{msgs:?}"
    );
}

#[test]
fn self_in_group_binds_module_name() {
    let msgs = messages(
        "use std::{fmt::{self, Display}, io};\n\
         pub fn a(_d: &dyn Display) { fmt::format(1); io::stdout(); }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn nested_group_import_resolves_across_files() {
    let mut engine = Engine::new();
    engine.load_files(vec![
        (
            "src/lib.rs".into(),
            "pub mod a;\npub mod b;\npub mod other;\n".into(),
        ),
        (
            "src/other.rs".into(),
            "pub fn helper() -> u8 { 2 }\n".into(),
        ),
        ("src/a.rs".into(), "pub mod inner;\n".into()),
        (
            "src/a/inner.rs".into(),
            "pub fn helper() -> u8 { 1 }\n".into(),
        ),
        (
            "src/b.rs".into(),
            "use crate::{a::{inner::helper}};\npub fn run() -> u8 { helper() }\n".into(),
        ),
    ]);
    let msgs: Vec<String> = engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
    let inner = engine.id_of("src/a/inner.rs").unwrap();
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|s| s.file == inner && s.name == "helper")
        .unwrap();
    assert_eq!(engine.graph().importers(&def).len(), 1);
    // the same-named decoy elsewhere is not imported
    let other = engine.id_of("src/other.rs").unwrap();
    let decoy = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|s| s.file == other && s.name == "helper")
        .unwrap();
    assert_eq!(engine.graph().importers(&decoy).len(), 0);
}

#[test]
fn glob_inside_a_group_joins_the_group_prefix() {
    let msgs = messages_many(&[
        ("src/lib.rs", "pub mod extract;\n"),
        (
            "src/extract/mod.rs",
            "pub mod rejection;\npub mod parts;\npub trait FromReq {}\n",
        ),
        ("src/extract/rejection.rs", "pub struct Bad;\n"),
        (
            "src/extract/parts.rs",
            "use super::{rejection::*, FromReq};\npub fn f<T: FromReq>(_b: Bad, _t: T) {}\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

fn messages_many(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_group_self_import_used_beside_a_same_named_local() {
    // ripgrep's regex/src/ast.rs: `fn f(ast: &ast::ClassSet)`, the path head
    // is the imported module even though a local of that name is in scope
    let msgs = messages(
        "use regex_syntax::ast::{self, Ast};\n\
         pub fn a(x: &Ast) -> usize { b(x) }\n\
         pub fn b(ast: &ast::ClassSet) -> usize { let _ = ast; 0 }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
