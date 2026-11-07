// extract answers with the reason when a selection cannot be moved without
// breaking the code, instead of a silent no-op or code that does not build.
use super::*;

const SRC: &str = "fn f(n: u32) -> u32 {\n    let ext = n + 1;\n    ext * 2\n}\n";

#[test]
fn an_unextractable_selection_reports_why() {
    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "src/m.rs", "text": SRC }))
        .unwrap();
    let start = SRC.find("let ext").unwrap();
    let end = SRC.find("n + 1;").unwrap() + "n + 1;".len();
    let err = server
        .dispatch(
            "extract",
            &json!({ "path": "src/m.rs", "start": start, "end": end, "name": "part" }),
        )
        .unwrap_err();
    assert!(err.contains("`ext`"), "{err}");
    let src = server
        .dispatch("source", &json!({ "path": "src/m.rs" }))
        .unwrap();
    assert_eq!(src, SRC);
}
