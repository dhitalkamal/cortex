// callers and callees take an optional 1-based `line`, like goto_definition,
// to pick among several same-named defs in one file.
use super::*;

const SRC: &str = "fn one() {}\nfn two() {}\nstruct S;\nimpl S {\n    fn run(&self) { one(); }\n}\nstruct T;\nimpl T {\n    fn run(&self) { two(); }\n}\n";

fn server() -> Server {
    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "r.rs", "text": SRC }))
        .unwrap();
    server
}

#[test]
fn callees_line_picks_the_def() {
    let mut s = server();
    let a = s
        .dispatch(
            "callees",
            &json!({ "path": "r.rs", "symbol": "run", "line": 5 }),
        )
        .unwrap();
    let b = s
        .dispatch(
            "callees",
            &json!({ "path": "r.rs", "symbol": "run", "line": 9 }),
        )
        .unwrap();
    assert!(a.contains("fn one"), "{a}");
    assert!(b.contains("fn two"), "{b}");
}

#[test]
fn callers_line_picks_the_def() {
    let mut s = server();
    let out = s
        .dispatch(
            "callers",
            &json!({ "path": "r.rs", "symbol": "one", "line": 1 }),
        )
        .unwrap();
    assert!(out.contains("fn run"), "{out}");
}

#[test]
fn schema_lists_line_for_both_tools() {
    let list = crate::schema::tool_schemas();
    for tool in ["callers", "callees"] {
        let t = list.iter().find(|t| t["name"] == tool).unwrap();
        assert!(t["inputSchema"]["properties"]["line"].is_object(), "{tool}");
    }
}
