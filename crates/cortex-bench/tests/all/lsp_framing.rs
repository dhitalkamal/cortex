use cortex_bench::lsp::{encode_message, parse_locations, path_to_uri, read_message, uri_to_path};
use serde_json::json;
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[test]
fn encode_read_round_trip() {
    let msg = json!({"jsonrpc":"2.0","id":1,"method":"x","params":{"s":"h\u{e9}llo"}});
    let bytes = encode_message(&msg);
    assert!(bytes.starts_with(b"Content-Length: "));
    let mut c = Cursor::new(bytes);
    assert_eq!(read_message(&mut c).unwrap(), msg);
}

#[test]
fn encode_length_counts_bytes_not_chars() {
    let bytes = encode_message(&json!({"a":"\u{e9}"}));
    let s = String::from_utf8(bytes).unwrap();
    let (head, body) = s.split_once("\r\n\r\n").unwrap();
    assert_eq!(head, format!("Content-Length: {}", body.len()));
}

#[test]
fn read_two_messages_back_to_back() {
    let mut bytes = encode_message(&json!({"n":1}));
    bytes.extend(encode_message(&json!({"n":2})));
    let mut c = Cursor::new(bytes);
    assert_eq!(read_message(&mut c).unwrap(), json!({"n":1}));
    assert_eq!(read_message(&mut c).unwrap(), json!({"n":2}));
}

#[test]
fn read_ignores_content_type_header() {
    let body = r#"{"ok":true}"#;
    let raw = format!(
        "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    let mut c = Cursor::new(raw.into_bytes());
    assert_eq!(read_message(&mut c).unwrap(), json!({"ok":true}));
}

#[test]
fn read_truncated_body_errors() {
    let raw = b"Content-Length: 50\r\n\r\n{\"a\":1}".to_vec();
    assert!(read_message(&mut Cursor::new(raw)).is_err());
}

#[test]
fn read_eof_and_missing_length_error() {
    assert!(read_message(&mut Cursor::new(Vec::new())).is_err());
    let raw = b"Content-Type: x\r\n\r\n{}".to_vec();
    assert!(read_message(&mut Cursor::new(raw)).is_err());
}

fn loc(path: &str, l: u32, c: u32) -> cortex_bench::model::RawLoc {
    cortex_bench::model::RawLoc {
        abs_path: PathBuf::from(path),
        line0: l,
        char0: c,
    }
}

#[test]
fn parse_null_is_empty() {
    assert!(parse_locations(&json!(null)).is_empty());
}

#[test]
fn parse_single_location() {
    let v = json!({"uri":"file:///a/b.rs","range":{"start":{"line":3,"character":4},"end":{"line":3,"character":9}}});
    assert_eq!(parse_locations(&v), vec![loc("/a/b.rs", 3, 4)]);
}

#[test]
fn parse_location_array() {
    let v = json!([
        {"uri":"file:///a.rs","range":{"start":{"line":1,"character":2},"end":{"line":1,"character":3}}},
        {"uri":"file:///b.rs","range":{"start":{"line":5,"character":0},"end":{"line":5,"character":3}}}
    ]);
    assert_eq!(
        parse_locations(&v),
        vec![loc("/a.rs", 1, 2), loc("/b.rs", 5, 0)]
    );
}

#[test]
fn parse_location_link_uses_selection_range() {
    let v = json!([{
        "targetUri":"file:///t.rs",
        "targetRange":{"start":{"line":10,"character":0},"end":{"line":20,"character":1}},
        "targetSelectionRange":{"start":{"line":10,"character":7},"end":{"line":10,"character":12}}
    }]);
    assert_eq!(parse_locations(&v), vec![loc("/t.rs", 10, 7)]);
}

#[test]
fn parse_drops_non_file_uris() {
    let v = json!([
        {"uri":"untitled:foo","range":{"start":{"line":1,"character":2},"end":{"line":1,"character":3}}},
        {"uri":"file:///ok.rs","range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}}}
    ]);
    assert_eq!(parse_locations(&v), vec![loc("/ok.rs", 0, 0)]);
}

#[test]
fn uri_round_trip_with_space() {
    let p = Path::new("/tmp/my dir/src/m\u{e9}.rs");
    let uri = path_to_uri(p);
    assert!(uri.starts_with("file:///tmp/my%20dir/"));
    assert!(uri.is_ascii());
    assert_eq!(uri_to_path(&uri), Some(p.to_path_buf()));
}

#[test]
fn uri_to_path_rejects_other_schemes_and_decodes() {
    assert_eq!(uri_to_path("http://x/y"), None);
    assert_eq!(
        uri_to_path("file:///a%2Bb/c"),
        Some(PathBuf::from("/a+b/c"))
    );
}

#[test]
fn content_modified_and_cancelled_are_retryable_others_are_not() {
    use cortex_bench::lsp::is_retryable;
    // the spec asks clients to retry these: server state moved under the request
    assert!(is_retryable(
        &json!({"code": -32801, "message": "content modified"})
    ));
    assert!(is_retryable(
        &json!({"code": -32800, "message": "cancelled"})
    ));
    assert!(!is_retryable(
        &json!({"code": -32601, "message": "no such method"})
    ));
    assert!(!is_retryable(&json!({"message": "no code"})));
}
