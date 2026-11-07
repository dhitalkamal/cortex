// argument validation for extract and rename: bad ranges and identifiers
// are rejected before they reach the engine.
use super::*;

fn open(server: &mut Server, path: &str, text: &str) {
    server
        .dispatch("open_file", &json!({ "path": path, "text": text }))
        .unwrap();
}

#[test]
fn extract_rejects_non_char_boundary_offsets_without_panicking() {
    let mut server = Server::new();
    // "fn f(){ aé }" - é spans bytes 9..11; end=10 lands mid-character.
    // This exact input used to crash the whole process.
    open(&mut server, "e.rs", "fn f(){ a\u{e9}; }");

    let err = server
        .dispatch(
            "extract",
            &json!({ "path": "e.rs", "start": 8, "end": 10, "name": "go" }),
        )
        .expect_err("non-char-boundary offsets must be rejected, not silently accepted");

    assert!(err.contains("character boundary"), "{err}");
}

#[test]
fn extract_rejects_empty_name() {
    let mut server = Server::new();
    open(&mut server, "e.rs", "fn f() { 1 + 1; }\n");

    let err = server
        .dispatch(
            "extract",
            &json!({ "path": "e.rs", "start": 9, "end": 14, "name": "" }),
        )
        .expect_err("empty extract name must be rejected");
    assert!(err.contains("invalid identifier"), "{err}");
}

#[test]
fn rename_rejects_name_with_whitespace() {
    let mut server = Server::new();
    open(
        &mut server,
        "e.rs",
        "fn helper() {}\nfn main() { helper(); }\n",
    );

    let err = server
        .dispatch(
            "rename",
            &json!({ "path": "e.rs", "symbol": "helper", "new_name": "a b" }),
        )
        .expect_err("rename target with whitespace must be rejected");
    assert!(err.contains("invalid identifier"), "{err}");
}

#[test]
fn rename_rejects_empty_name() {
    let mut server = Server::new();
    open(
        &mut server,
        "e.rs",
        "fn helper() {}\nfn main() { helper(); }\n",
    );

    let err = server
        .dispatch(
            "rename",
            &json!({ "path": "e.rs", "symbol": "helper", "new_name": "" }),
        )
        .expect_err("empty rename target must be rejected");
    assert!(err.contains("invalid identifier"), "{err}");
}

#[test]
fn extract_with_valid_char_boundary_offsets_still_works() {
    let mut server = Server::new();
    open(&mut server, "e.rs", "fn f(){ a\u{e9}; }");

    // start=8 (before 'a'), end=11 (right after the 2-byte é) are both
    // valid boundaries - this must keep working after the fix.
    let ok = server.dispatch(
        "extract",
        &json!({ "path": "e.rs", "start": 8, "end": 11, "name": "go" }),
    );
    assert!(ok.is_ok(), "{ok:?}");
}
