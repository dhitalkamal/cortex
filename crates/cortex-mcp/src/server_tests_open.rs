// open_file on a file the loaded project already has must update that file,
// not register a second copy. With an absolute path it used to add a ghost
// file that doubled find_usages, overview and callees for the whole session
// (found in the warden cortex tour).
use super::*;

fn loaded() -> (Server, String) {
    let root = format!("{}/fixtures/compact", env!("CARGO_MANIFEST_DIR"));
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    (server, root)
}

fn usages(server: &mut Server) -> String {
    server
        .dispatch(
            "find_usages",
            &json!({ "path": "src/util.rs", "symbol": "helper" }),
        )
        .unwrap()
}

const UTIL: &str =
    "pub fn helper(x: i32) -> i32 {\n    x + 1\n}\n\npub fn lonely() -> i32 {\n    42\n}\n";

#[test]
fn reopening_a_loaded_file_by_any_path_keeps_one_copy() {
    let (mut server, root) = loaded();
    let want_usages = usages(&mut server);
    let want_overview = server.dispatch("overview", &json!({})).unwrap();
    let absolute = format!("{root}/src/util.rs");
    let trailing = format!("{root}/./src/util.rs");
    for path in [
        absolute.as_str(),
        trailing.as_str(),
        "src/util.rs",
        "./src/util.rs",
    ] {
        server
            .dispatch("open_file", &json!({ "path": path, "text": UTIL }))
            .unwrap();
        assert_eq!(usages(&mut server), want_usages, "after open_file {path}");
        assert_eq!(
            server.dispatch("overview", &json!({})).unwrap(),
            want_overview,
            "after open_file {path}"
        );
    }
}

#[test]
fn reopening_by_absolute_path_updates_the_loaded_file() {
    let (mut server, root) = loaded();
    let text = format!("{UTIL}\npub fn extra() -> i32 {{\n    helper(3)\n}}\n");
    server
        .dispatch(
            "open_file",
            &json!({ "path": format!("{root}/src/util.rs"), "text": text }),
        )
        .unwrap();
    let out = usages(&mut server);
    assert!(out.contains("src/util.rs:10:"), "{out}");
    let outline = server.dispatch("outline", &json!({})).unwrap();
    assert_eq!(outline.matches("extra").count(), 1, "{outline}");
}
