use cortex_bench::lsp::LspClient;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MAIN_RS: &str = "fn helper() -> u32 { 1 }\n// h\u{e9}llo\nfn main() { let x = helper(); }\n";

fn temp_project() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("cortex-bench-live-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/main.rs"), MAIN_RS).unwrap();
    dir
}

#[test]
#[ignore = "needs rust-analyzer on PATH"]
fn definition_and_references_against_rust_analyzer() {
    // canonicalize so uris match what the server reports (/var vs /private/var)
    let root = temp_project().canonicalize().unwrap();
    let main = root.join("src/main.rs");
    let t0 = Instant::now();
    let mut c = LspClient::start_rust_analyzer(&root, Duration::from_secs(120)).unwrap();
    eprintln!("ready after {:?}", t0.elapsed());
    c.open(&main, MAIN_RS).unwrap();

    // call site is on line index 2; char offset is in utf-8 bytes
    let call_char = MAIN_RS.lines().nth(2).unwrap().rfind("helper").unwrap() as u32;
    let defs = c.definition(&main, 2, call_char).unwrap();
    eprintln!("defs: {defs:?}");
    assert!(defs.iter().any(|l| l.abs_path == main && l.line0 == 0));

    let refs = c.references(&main, 0, 3).unwrap();
    eprintln!("refs: {refs:?}");
    assert!(refs.iter().any(|l| l.abs_path == main && l.line0 == 2));

    c.shutdown().unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}
