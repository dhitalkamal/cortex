// the name-based tools (goto_definition, find_usages, rename, ...) take a
// `symbol` and a `path`. the name may be only used in that file, not defined
// there: then the first use is taken, or the one on the optional `line`.
use super::*;

// a server with a small rust crate opened in memory.
fn server() -> Server {
    let mut server = Server::new();
    for (path, text) in [
        ("src/a.rs", "pub fn helper() -> i32 { 1 }\n"),
        ("src/b.rs", "pub fn helper() -> i32 { 2 }\n"),
        (
            "src/user.rs",
            "fn run() -> i32 {\n    crate::a::helper()\n        + crate::b::helper()\n}\n",
        ),
    ] {
        server
            .dispatch("open_file", &json!({ "path": path, "text": text }))
            .unwrap();
    }
    server
}

#[test]
fn goto_definition_from_a_file_that_only_uses_the_name() {
    let out = server()
        .dispatch(
            "goto_definition",
            &json!({ "path": "src/user.rs", "symbol": "helper" }),
        )
        .unwrap();
    assert!(out.starts_with("src/a.rs:1:"), "first use is crate::a::helper: {out}");
}

#[test]
fn find_usages_from_a_file_that_only_uses_the_name() {
    let out = server()
        .dispatch(
            "find_usages",
            &json!({ "path": "src/user.rs", "symbol": "helper" }),
        )
        .unwrap();
    assert_eq!(out, "src/user.rs:2:15: crate::a::helper()", "a's only call");
}
