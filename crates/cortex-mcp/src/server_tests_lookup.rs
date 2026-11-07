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
    assert!(
        out.starts_with("src/a.rs:1:"),
        "first use is crate::a::helper: {out}"
    );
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

#[test]
fn line_picks_which_use_of_the_name() {
    let mut server = server();
    let goto = |server: &mut Server, line: u64| {
        server
            .dispatch(
                "goto_definition",
                &json!({ "path": "src/user.rs", "symbol": "helper", "line": line }),
            )
            .unwrap()
    };
    assert!(goto(&mut server, 2).starts_with("src/a.rs:1:"));
    assert!(
        goto(&mut server, 3).starts_with("src/b.rs:1:"),
        "line 3 is crate::b::helper"
    );
}

#[test]
fn only_lookup_tools_advertise_line() {
    let mut server = Server::new();
    let resp = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .unwrap();
    let has_line = |name: &str| {
        resp["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("no tool {name}"))["inputSchema"]["properties"]
            .get("line")
            .is_some()
    };
    // callers/callees pick a def by name, so they take line to choose one
    for t in [
        "goto_definition",
        "find_usages",
        "context",
        "rename",
        "callers",
        "callees",
    ] {
        assert!(has_line(t), "{t} looks up by name, so it takes line");
    }
    for t in ["quick_fixes", "apply_quick_fix"] {
        assert!(!has_line(t), "{t} does not use the lookup, so no line");
    }
}

#[test]
fn a_name_absent_from_the_file_says_so() {
    let err = server()
        .dispatch(
            "goto_definition",
            &json!({ "path": "src/user.rs", "symbol": "missing" }),
        )
        .unwrap_err();
    assert_eq!(err, "no symbol named missing in src/user.rs");
    let err = server()
        .dispatch(
            "goto_definition",
            &json!({ "path": "src/user.rs", "symbol": "helper", "line": 1 }),
        )
        .unwrap_err();
    assert_eq!(err, "no symbol named helper on line 1 of src/user.rs");
}

#[test]
fn relative_path_resolves_against_the_loaded_root() {
    let root = format!("{}/fixtures/compact", env!("CARGO_MANIFEST_DIR"));
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let ask = |server: &mut Server, tool: &str, path: &str| {
        server.dispatch(tool, &json!({ "path": path, "symbol": "helper" }))
    };
    let absolute = format!("{root}/src/util.rs");
    for tool in ["find_usages", "goto_definition", "context"] {
        let want = ask(&mut server, tool, &absolute).unwrap();
        for rel in ["src/util.rs", "./src/util.rs"] {
            assert_eq!(
                ask(&mut server, tool, rel).unwrap(),
                want,
                "{tool} with {rel}"
            );
        }
    }
    let deps = server
        .dispatch("dependencies", &json!({ "path": "src/a.rs" }))
        .unwrap();
    assert!(deps.contains("src/util.rs"), "{deps}");
}

fn loaded_compact() -> (Server, String) {
    let root = format!("{}/fixtures/compact", env!("CARGO_MANIFEST_DIR"));
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    (server, root)
}

#[test]
fn dotted_relative_paths_resolve_like_the_plain_path() {
    let (mut server, root) = loaded_compact();
    let absolute = format!("{root}/src/util.rs");
    for tool in ["find_usages", "goto_definition", "context"] {
        let args = |path: &str| json!({ "path": path, "symbol": "helper" });
        let want = server.dispatch(tool, &args(&absolute)).unwrap();
        for rel in ["src/../src/util.rs", "./src/./util.rs", "src/x/../util.rs"] {
            assert_eq!(
                server.dispatch(tool, &args(rel)).unwrap(),
                want,
                "{tool} with {rel}"
            );
        }
    }
    let want = server
        .dispatch("dependencies", &json!({ "path": "src/a.rs" }))
        .unwrap();
    for rel in ["src/../src/a.rs", "./src/./a.rs", "src/x/../a.rs"] {
        assert_eq!(
            server
                .dispatch("dependencies", &json!({ "path": rel }))
                .unwrap(),
            want,
            "dependencies with {rel}"
        );
    }
}

#[test]
fn relative_paths_that_escape_the_root_are_not_open() {
    let (mut server, _root) = loaded_compact();
    for rel in ["../x.rs", "src/../../x.rs", "../compact/src/util.rs"] {
        for tool in ["find_usages", "goto_definition", "context"] {
            assert_eq!(
                server.dispatch(tool, &json!({ "path": rel, "symbol": "helper" })),
                Err(format!("file not open: {rel}")),
                "{tool} with {rel}"
            );
        }
        assert_eq!(
            server.dispatch("dependencies", &json!({ "path": rel })),
            Err(format!("file not open: {rel}")),
            "dependencies with {rel}"
        );
    }
}
