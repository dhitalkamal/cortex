// rust `mod` is a scope even inside one file: `mod tests { use super::f; }`
// imports the outer `f`, it does not shadow it. and a plain `mod sub;` in
// src/a.rs (with src/a/sub.rs) is a path head for `sub::f()`, not a dead end.
use cortex_core::Engine;

fn load(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
}

fn messages(engine: &Engine) -> Vec<String> {
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn inline_test_module_importing_super_fn_is_not_shadowing() {
    let engine = load(&[(
        "src/lib.rs",
        "pub fn captures() -> i32 { 1 }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             use super::captures;\n\
             #[test]\n\
             fn t() { assert_eq!(captures(), 1); }\n\
         }\n",
    )]);
    let msgs = messages(&engine);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn child_module_head_reaches_fn_in_non_mod_rs_layout() {
    let engine = load(&[
        (
            "src/lib.rs",
            "mod index;\npub fn go() { index::build(); }\n",
        ),
        (
            "src/index.rs",
            "mod rust_mods;\npub fn build() { rust_mods::path_overrides(); }\n",
        ),
        (
            "src/index/rust_mods.rs",
            "pub(super) fn path_overrides() {}\n",
        ),
    ]);
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|s| s.name == "path_overrides")
        .expect("def");
    let uses = engine.graph().usages(&def);
    assert_eq!(uses.len(), 1, "usages: {uses:?}");
    let msgs = messages(&engine);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unused_import_inside_inline_module_is_still_reported() {
    let engine = load(&[(
        "src/lib.rs",
        "pub fn captures() -> i32 { 1 }\n\
         pub fn other() -> i32 { 2 }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             use super::{captures, other};\n\
             #[test]\n\
             fn t() { assert_eq!(captures(), 1); }\n\
         }\n",
    )]);
    assert_eq!(messages(&engine), vec!["unused import `other`"]);
}

#[test]
fn edit_inside_inline_module_keeps_its_scope() {
    use cortex_core::Intent;
    let src = "pub fn captures() -> i32 { 1 }\n\
               #[cfg(test)]\n\
               mod tests {\n\
                   use super::captures;\n\
                   #[test]\n\
                   fn t() { assert_eq!(captures(), 1); }\n\
               }\n";
    let mut engine = Engine::new();
    let file = engine.open("src/lib.rs", src);
    // a keystroke inside the test fn re-extracts only that part of the file
    let at = src.find("assert_eq").unwrap();
    engine.apply(Intent::Edit {
        file,
        start: at,
        old_end: at,
        text: " ".into(),
    });
    let msgs: Vec<String> = engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn edit_above_inline_module_shifts_its_offsets_like_a_cold_open() {
    use cortex_core::Intent;
    let src = "fn a() {}\n\
               mod tests {\n\
                   use super::a;\n\
                   fn t() { a(); }\n\
               }\n";
    let mut engine = Engine::new();
    let file = engine.open("src/lib.rs", src);
    // byte 8 is inside `fn a() {}`: only that item is re-extracted and the
    // mod after it is shifted
    engine.apply(Intent::Edit {
        file,
        start: 8,
        old_end: 8,
        text: " let x = 1; ".into(),
    });
    let edited = format!("{} let x = 1; {}", &src[..8], &src[8..]);
    let mut cold = Engine::new();
    cold.open("src/lib.rs", &edited);
    let offsets = |e: &Engine| {
        let mut v: Vec<(usize, Option<usize>)> = e
            .graph()
            .definitions()
            .into_iter()
            .map(|s| (s.start_byte, s.inline_mod))
            .collect();
        v.sort();
        v
    };
    assert_eq!(offsets(&engine), offsets(&cold));
}
