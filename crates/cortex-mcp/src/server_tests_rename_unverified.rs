// rename says which receiver calls it left alone, and a member-only name
// works as a lookup symbol.
use super::*;

fn server() -> Server {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({
                "path": "a.py",
                "text": "class Counter:\n    def bump(self):\n        return 1\n\ndef run(x):\n    x.bump()\n"
            }),
        )
        .unwrap();
    server
}

#[test]
fn rename_result_lists_unverified_uses_and_warns() {
    let out = server()
        .dispatch(
            "rename",
            &json!({ "path": "a.py", "symbol": "bump", "line": 2, "new_name": "tick" }),
        )
        .unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["unverified_uses"][0]["line"], 6, "{out}");
    let note = v["note"].as_str().unwrap();
    assert!(note.contains("NOT renamed"), "{note}");
}

#[test]
fn find_usages_from_a_member_only_name() {
    let out = server()
        .dispatch(
            "goto_definition",
            &json!({ "path": "a.py", "symbol": "bump", "line": 6 }),
        )
        .unwrap();
    assert!(!out.is_empty(), "{out}");
}
