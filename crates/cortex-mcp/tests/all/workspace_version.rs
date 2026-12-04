// every crate takes its version from [workspace.package], so the release tag,
// `cortex-mcp --version` and the mcp serverInfo always agree.
use std::fs;
use std::path::Path;

fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/<name> layout")
}

#[test]
fn workspace_declares_the_release_version() {
    let toml = fs::read_to_string(workspace_root().join("Cargo.toml")).unwrap();
    let pkg = toml
        .split("[workspace.package]")
        .nth(1)
        .expect("a [workspace.package] table");
    assert!(pkg.contains("version = \"0.3.0\""), "{pkg}");
}

#[test]
fn every_crate_inherits_the_workspace_version() {
    let crates = workspace_root().join("crates");
    let mut seen = 0;
    for entry in fs::read_dir(crates).unwrap().flatten() {
        let manifest = entry.path().join("Cargo.toml");
        let Ok(toml) = fs::read_to_string(&manifest) else {
            continue;
        };
        seen += 1;
        assert!(
            toml.contains("version.workspace = true"),
            "{} sets its own version",
            manifest.display()
        );
    }
    assert!(seen >= 5, "found only {seen} crates");
}

#[test]
fn the_binary_reports_the_workspace_version() {
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.3.0");
}
