// rust uses that are not calls or paths: a fn passed as a value, a const in an
// expression, names inside macro arguments and `{name}` format captures, and
// the head of `Type::Variant { .. }`. they count as uses, so nothing they use
// is reported unused; an unknown one stays silent (macros can hold anything).
use cortex_core::Engine;

// every diagnostic message (graph inspections plus the param lint) for a
// whole-program load, where top-level unused detection is on.
fn messages(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn fn_values_and_consts_in_expressions_are_uses() {
    let msgs = messages(&[(
        "src/lib.rs",
        "const LIMIT: usize = 3;\n\
         fn render_a() -> usize { 1 }\n\
         fn render_b() -> usize { 2 }\n\
         pub fn run() -> usize {\n\
         \x20   let forms = [render_a, render_b];\n\
         \x20   forms.iter().map(|f| f()).sum::<usize>() + LIMIT\n\
         }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn names_inside_macro_arguments_are_uses_and_unknowns_stay_silent() {
    let msgs = messages(&[
        ("src/limits.rs", "pub const MAX_CHARS: usize = 80;\n"),
        (
            "src/lib.rs",
            "use crate::limits::MAX_CHARS;\n\
             fn join_pairs(v: &[u8]) -> String { format!(\"{:?}\", v) }\n\
             pub fn check(len: usize) -> String {\n\
             \x20   assert!(len <= MAX_CHARS, \"too long\");\n\
             \x20   println!(\"{}\", not_defined_anywhere);\n\
             \x20   format!(\"pairs {}\", join_pairs(&[1, 2]))\n\
             }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn private_unused_const_is_still_reported() {
    let msgs = messages(&[(
        "src/lib.rs",
        "const USED: u8 = 1;\nconst DEAD: u8 = 2;\npub fn v() -> u8 { USED }\n",
    )]);
    assert_eq!(msgs, vec!["unused constant `DEAD`".to_string()]);
}

#[test]
fn format_string_captures_are_uses() {
    let msgs = messages(&[
        ("src/limits.rs", "pub const LIMIT: usize = 3;\n"),
        (
            "src/lib.rs",
            "use crate::limits::LIMIT;\n\
             pub fn scratch(tag: &str, width: usize) -> String {\n\
             \x20   format!(\"dir-{tag}-{LIMIT}-{width:>4}\")\n\
             }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn struct_variant_literal_path_head_is_a_use() {
    let msgs = messages(&[
        (
            "src/intent.rs",
            "pub enum Intent { Rename { file: u32 } }\n",
        ),
        (
            "src/lib.rs",
            "use crate::intent::Intent;\npub fn make() { let _ = Intent::Rename { file: 1 }; }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn associated_type_in_a_trait_impl_is_not_unused() {
    let msgs = messages(&[(
        "src/lib.rs",
        "pub struct Chunks;\n\
         impl Iterator for Chunks {\n\
         \x20   type Item = u8;\n\
         \x20   fn next(&mut self) -> Option<u8> { None }\n\
         }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn derives_macros_modules_and_method_traits_count_as_used() {
    let msgs = messages(&[
        ("src/symbols.rs", "pub fn extract() -> u8 { 1 }\n"),
        (
            "src/lib.rs",
            "use crate::symbols;\n\
             use serde::Serialize;\n\
             use serde_json::json;\n\
             use std::io::Write;\n\
             #[derive(Serialize)]\n\
             pub struct Report { n: u8 }\n\
             pub fn run(out: &mut Vec<u8>) -> u8 {\n\
             \x20   let _ = json!({ \"n\": 1 });\n\
             \x20   out.write_all(b\"x\").unwrap();\n\
             \x20   symbols::extract()\n\
             }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
