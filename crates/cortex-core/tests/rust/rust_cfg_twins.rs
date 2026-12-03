// platform-gated alternatives (`#[cfg(unix)] fn f` next to `#[cfg(windows)]
// fn f`) are one item per build, not a redefinition.
use cortex_core::Engine;

fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("src/main.rs", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn cfg_twins_are_not_duplicates() {
    let msgs = messages(
        "pub struct P;\nimpl P {\n\
         \x20   #[cfg(unix)]\n    pub fn from_path() -> u8 { 1 }\n\
         \x20   #[cfg(not(unix))]\n    pub fn from_path() -> u8 { 2 }\n}\n\
         #[cfg(windows)]\npub fn dev() {}\n#[cfg(unix)]\npub fn dev() {}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn plain_redefinition_is_still_reported() {
    let msgs = messages("pub fn dev() {}\npub fn dev() {}\n");
    assert_eq!(msgs, vec!["duplicate definition `dev`".to_string()]);
}
