// open_file on a language cortex does not support answers with an error
// naming the supported ones. It used to reach Engine::open, which panicked
// on an unknown extension and took the server down.
use super::*;

#[test]
fn open_file_refuses_unsupported_languages_without_crashing() {
    let mut server = Server::new();
    for path in ["src/A.java", "lib/x.rb", "m.c", "notes.txt"] {
        let err = server
            .dispatch("open_file", &json!({ "path": path, "text": "x\n" }))
            .unwrap_err();
        assert!(err.contains("not supported"), "{path}: {err}");
        assert!(err.contains("rust") && err.contains("go"), "{path}: {err}");
    }
    // the server is still up and a supported file opens
    server
        .dispatch(
            "open_file",
            &json!({ "path": "src/m.rs", "text": "fn f() {}\n" }),
        )
        .unwrap();
}
