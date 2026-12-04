// ci and release builds must install the same rust as rust-toolchain.toml, or
// a lint that exists on one version only fails ci but passes locally.
use std::fs;
use std::path::Path;

fn read(rel: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn pinned_channel() -> String {
    let toml = read("rust-toolchain.toml");
    let line = toml
        .lines()
        .find(|l| l.trim_start().starts_with("channel"))
        .expect("a channel line");
    line.split('"')
        .nth(1)
        .expect("a quoted channel")
        .to_string()
}

#[test]
fn the_channel_is_an_exact_version() {
    let ch = pinned_channel();
    assert_eq!(ch.split('.').count(), 3, "{ch} is not x.y.z");
    assert!(ch.chars().all(|c| c.is_ascii_digit() || c == '.'), "{ch}");
}

#[test]
fn every_workflow_installs_the_pinned_toolchain() {
    let want = format!("toolchain: {}", pinned_channel());
    for wf in [".github/workflows/ci.yml", ".github/workflows/release.yml"] {
        let text = read(wf);
        let uses = text.matches("dtolnay/rust-toolchain@").count();
        assert!(uses > 0, "{wf} installs no toolchain");
        assert_eq!(
            text.matches(&want).count(),
            uses,
            "{wf} must use `{want}` at every install"
        );
    }
}
