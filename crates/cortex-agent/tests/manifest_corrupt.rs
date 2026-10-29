// tests that a corrupt, older or unknown-version manifest.json is reported unusable by
// Manifest::read (pinned shape: Err, never a panic, never Ok) and a current one round-trips.
use std::path::PathBuf;

use cortex_agent::manifest::{Entry, Manifest, FORMAT_VERSION};

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mancorrupt-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// plant raw bytes as manifest.json and read it back
fn read_with(tag: &str, bytes: &[u8]) -> Result<Manifest, String> {
    let dir = scratch(tag);
    std::fs::write(dir.join("manifest.json"), bytes).unwrap();
    Manifest::read(&dir)
}

fn entry_json() -> &'static str {
    r#"{"path":"a.rs","size":3,"mtime":1,"hash":"00"}"#
}

#[test]
fn empty_file_is_unusable() {
    assert!(read_with("empty", b"").is_err());
}

#[test]
fn truncated_json_is_unusable() {
    let full = format!(
        r#"{{"version":{FORMAT_VERSION},"entries":[{}]}}"#,
        entry_json()
    );
    let cut = &full.as_bytes()[..full.len() - 7];
    assert!(read_with("trunc", cut).is_err());
}

#[test]
fn garbage_bytes_are_unusable() {
    assert!(read_with("garbage", &[0xff, 0xfe, 0x00, 0x80, 0xc3, 0x28, 0x7b]).is_err());
}

#[test]
fn wrong_shape_is_unusable() {
    assert!(read_with("obj", b"{}").is_err());
    assert!(read_with("arr", b"[]").is_err());
    assert!(read_with("num", b"42").is_err());
}

#[test]
fn older_version_is_unusable() {
    let text = format!(r#"{{"version":0,"entries":[{}]}}"#, entry_json());
    let r = read_with("v0", text.as_bytes());
    assert!(r.is_err(), "version 0 must not be reported usable: {r:?}");
}

#[test]
fn newer_unknown_version_is_unusable() {
    let text = format!(r#"{{"version":99,"entries":[{}]}}"#, entry_json());
    let r = read_with("v99", text.as_bytes());
    assert!(r.is_err(), "version 99 must not be reported usable: {r:?}");
}

#[test]
fn current_version_with_entry_missing_field_is_unusable() {
    let text = format!(
        r#"{{"version":{FORMAT_VERSION},"entries":[{{"path":"a.rs","size":3,"mtime":1}}]}}"#
    );
    assert!(read_with("nofield", text.as_bytes()).is_err());
}

#[test]
fn missing_file_is_unusable() {
    assert!(Manifest::read(&scratch("missing")).is_err());
}

#[test]
fn current_manifest_round_trips() {
    let dir = scratch("roundtrip");
    let m = Manifest {
        version: FORMAT_VERSION,
        entries: vec![Entry {
            path: "a.rs".into(),
            size: 3,
            mtime: 1,
            hash: "00".into(),
        }],
    };
    m.write(&dir).unwrap();
    assert_eq!(Manifest::read(&dir).unwrap(), m);
}
