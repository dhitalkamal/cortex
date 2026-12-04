// scripts/release-check.sh gates the release workflow: it passes only when the
// pushed tag is v<workspace version>, so released binaries never report a
// version other than their tag.
use std::path::Path;
use std::process::Command;

fn check(tag: &str) -> (bool, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("scripts/release-check.sh"))
        .arg(tag)
        .output()
        .expect("run sh");
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn the_matching_tag_passes() {
    let tag = format!("v{}", env!("CARGO_PKG_VERSION"));
    let (ok, text) = check(&tag);
    assert!(ok, "{text}");
}

#[test]
fn a_different_version_fails() {
    let (ok, text) = check("v9.9.9");
    assert!(!ok, "{text}");
    assert!(text.contains("does not match"), "{text}");
}

#[test]
fn a_tag_without_the_v_prefix_fails() {
    let (ok, _) = check(env!("CARGO_PKG_VERSION"));
    assert!(!ok);
}

#[test]
fn a_missing_tag_fails() {
    let (ok, _) = check("");
    assert!(!ok);
}
