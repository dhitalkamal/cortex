//! build script: embeds the short git commit as CORTEX_GIT_COMMIT.
mod build_support;

use std::path::PathBuf;

fn main() {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    println!(
        "cargo:rustc-env=CORTEX_GIT_COMMIT={}",
        build_support::short_commit(&dir)
    );
    let paths = build_support::rerun_paths(&dir);
    if paths.is_empty() {
        // without this cargo would rerun the script on every build
        println!("cargo:rerun-if-changed=build.rs");
    }
    for path in paths {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}
