// rust diagnostics false positives found on real repos (tokei, delta,
// hyperfine, zoxide): each case must stay quiet, and the matching true
// positive must still be reported.
use cortex_core::Engine;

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

fn one(src: &str) -> Vec<String> {
    messages(&[("src/main.rs", src)])
}

#[test]
fn width_arg_in_format_spec_is_a_use() {
    let msgs = messages(&[
        ("src/main.rs", "mod a;\nmod b;\nfn main() { b::f(); }\n"),
        ("src/a.rs", "pub const W: usize = 4;\n"),
        (
            "src/b.rs",
            "use crate::a::W;\npub fn f() { println!(\"{:>W$}\", 1); println!(\"{:.P$} {:>1$}\", 1.0, 2); }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn width_arg_with_named_value_is_a_use() {
    let msgs = one("fn main() { let w = 5; let v = 1; println!(\"{v:>w$}\"); }\n");
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unused_const_next_to_format_is_still_reported() {
    let msgs = one("const W: usize = 4;\nfn main() { println!(\"{:>5}\", 1); }\n");
    assert_eq!(msgs, vec!["unused constant `W`".to_string()]);
}

#[test]
fn comment_between_attribute_and_fn_keeps_attribute() {
    let msgs = one("#[test]\n#[ignore]\n// slow on ci\nfn slow() {}\n\
         #[test]\n/* why */\n/// docs\nfn other() {}\nfn main() {}\n");
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn plain_comment_before_fn_is_not_an_attribute() {
    let msgs = one("// note\nfn lonely() {}\nfn main() {}\n");
    assert_eq!(msgs, vec!["unused function `lonely`".to_string()]);
}

#[test]
fn serde_string_paths_are_uses() {
    let msgs = one(
        "use serde::Serialize;\n\
         fn ser<S>(_x: &u8, _s: S) {}\nfn de() {}\nfn skip(_x: &u8) -> bool { true }\nfn dflt() -> u8 { 0 }\n\
         #[derive(Serialize)]\nstruct P {\n\
         #[serde(serialize_with = \"ser\", deserialize_with = \"de\")]\na: u8,\n\
         #[serde(skip_serializing_if = \"skip\", default = \"dflt\")]\nb: u8,\n}\n\
         fn main() { let _ = P { a: 1, b: 2 }; }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn serde_with_module_path_uses_module_and_fn() {
    let msgs = one(
        "mod helpers { pub fn serialize() {} }\nfn tail() {}\n\
         struct P {\n#[serde(with = \"helpers\")]\na: u8,\n#[serde(serialize_with = \"self::tail\")]\nb: u8,\n}\n\
         fn main() { let _ = P { a: 1, b: 2 }; }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unrelated_string_in_attribute_is_not_a_use() {
    let msgs = one("fn ser() {}\n#[doc = \"ser\"]\nstruct P;\nfn main() { let _ = P; }\n");
    assert_eq!(msgs, vec!["unused function `ser`".to_string()]);
}

#[test]
fn outside_trait_import_with_method_call_is_not_unused() {
    let msgs = messages(&[
        (
            "src/main.rs",
            "mod a;\nmod b;\nfn main() { a::f(); b::g(); }\n",
        ),
        (
            "src/a.rs",
            "use num::Zero;\npub fn f() -> u8 { let t = u8::zero(); t }\n",
        ),
        (
            "src/b.rs",
            "use num::Zero;\npub fn g() { let _ = 1; Zero::zero(); }\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn outside_trait_import_with_assoc_call_or_method_call() {
    // WidthStr is named in a.rs, so "never named anywhere" does not apply
    let msgs = messages(&[
        (
            "src/main.rs",
            "mod a;\nmod b;\nmod c;\nmod d;\nfn main() { a::f(); b::g(); c::h(); d::k(); }\n",
        ),
        (
            "src/a.rs",
            "use w::WidthStr;\npub fn f(_s: &dyn WidthStr) {}\n",
        ),
        (
            "src/b.rs",
            "use w::WidthStr;\npub fn g(s: &str) -> usize { s.width() }\n",
        ),
        (
            "src/c.rs",
            "use w::WidthStr;\npub struct A;\npub fn h() { let _ = A::parse(); }\n",
        ),
        ("src/d.rs", "use w::WidthStr;\npub fn k() {}\n"),
    ]);
    assert_eq!(msgs, vec!["unused import `WidthStr`".to_string()]);
}

#[test]
fn outside_function_import_is_still_reported_in_file_with_calls() {
    // only CamelCase names can be traits; a lowercase fn import is not
    let msgs = one("use std::mem::swap;\nfn main() { let v = vec![1]; v.len(); }\n");
    assert_eq!(msgs, vec!["unused import `swap`".to_string()]);
}

#[test]
fn include_makes_included_file_visible() {
    let msgs = messages(&[
        (
            "build.rs",
            "include!(\"src/cli.rs\");\nfn main() { let _c = build_command(); }\n",
        ),
        ("src/cli.rs", "pub fn build_command() -> u8 { 1 }\n"),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unresolved_name_in_file_with_include_is_silent() {
    let msgs = one(
        "include!(concat!(env!(\"OUT_DIR\"), \"/gen.rs\"));\nfn main() { let _x = generated(); }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unresolved_name_without_include_is_still_reported() {
    let msgs = one("fn main() { let _x = generated(); }\n");
    assert_eq!(msgs, vec!["unresolved reference `generated`".to_string()]);
}

#[test]
fn template_rust_files_are_not_checked() {
    let msgs = messages(&[(
        "src/language_type.tera.rs",
        "use a::B;\nfn nothing() {}\n{% for x in y %}{{ x }}{% endfor %}\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn attributed_parameter_is_not_unused() {
    let msgs = one(
        "#[rstest]\nfn t(#[values(1, 2)] a: u8, #[case] b: u8) {}\nfn plain(c: u8) {}\nfn main() { plain(1); }\n",
    );
    assert_eq!(msgs, vec!["unused parameter `c`".to_string()]);
}

#[test]
fn fixture_directory_files_have_no_diagnostics() {
    let src = "fn orphan() {}\nfn main() {}\n";
    let msgs = messages(&[
        ("tests/data/sample.rs", src),
        ("tests/fixtures/sample.rs", src),
        ("src/lib.rs", src),
    ]);
    assert_eq!(msgs, vec!["unused function `orphan`".to_string()]);
}
