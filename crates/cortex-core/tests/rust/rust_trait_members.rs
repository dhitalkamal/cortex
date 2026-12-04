// misc rust name-space rules: trait default methods are members, an inline
// `mod tests` has its own names, a `mod x;` does not shadow a value import
// `x`, and a glob import of something we cannot see can supply any name.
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

#[test]
fn private_trait_default_method_is_not_an_unused_function() {
    let msgs = messages(&[(
        "src/main.rs",
        "trait Flag { fn short(&self) -> u8 { 0 } fn long(&self) -> u8; }\nstruct A;\nimpl Flag for A { fn long(&self) -> u8 { 1 } }\nfn main() { let _ = A.long(); }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn inline_test_mod_may_reuse_a_function_name() {
    let msgs = messages(&[(
        "src/lib.rs",
        "pub fn check() {}\n#[cfg(test)]\nmod tests {\n    fn check() {}\n    #[test]\n    fn t() { check(); }\n}\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn module_declaration_does_not_shadow_a_value_import() {
    let msgs = messages(&[
        (
            "src/lib.rs",
            "mod hostname;\npub use self::hostname::hostname;\n",
        ),
        ("src/hostname.rs", "pub fn hostname() -> u8 { 1 }\n"),
        (
            "src/main.rs",
            "mod hostname;\nuse hostname::hostname;\nfn main() { hostname(); }\n",
        ),
    ]);
    assert!(!msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}

#[test]
fn glob_of_an_enum_supplies_variant_names() {
    let msgs = messages(&[(
        "src/main.rs",
        "enum Token { Class { n: u8 }, Any }\nfn f() -> Token {\n    use self::Token::*;\n    if true { Any } else { Class { n: 1 } }\n}\nfn main() { f(); }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn let_condition_binding_does_not_hide_the_called_fn() {
    let msgs = messages(&[(
        "src/main.rs",
        "fn name() -> Option<u8> { None }\nfn main() { if let Some(name) = name() { let _ = name; } }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn use_inside_a_fn_body_does_not_shadow_the_fn() {
    let msgs = messages(&[(
        "src/lib.rs",
        "pub fn escape(s: &str) -> String { s.to_string() }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn escape() {\n        use super::escape;\n        assert_eq!(\"a\", escape(\"a\"));\n    }\n}\n",
    )]);
    assert!(!msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}

#[test]
fn imported_fn_called_from_a_same_named_method_is_used() {
    let msgs = messages(&[
        (
            "src/lib.rs",
            "use crate::interpolate::interpolate;\nmod interpolate;\n\
             pub trait Caps { fn interpolate(&self, r: &[u8]) -> Vec<u8> { interpolate(r) } }\n",
        ),
        (
            "src/interpolate.rs",
            "pub fn interpolate(r: &[u8]) -> Vec<u8> { r.to_vec() }\n",
        ),
    ]);
    assert!(
        !msgs.iter().any(|m| m.contains("unused import")),
        "{msgs:?}"
    );
}

#[test]
fn mod_and_fn_with_one_name_are_not_duplicates() {
    let msgs = messages(&[
        (
            "src/main.rs",
            "mod search;\nfn search() -> u8 { search::run() }\nfn main() { search(); }\n",
        ),
        ("src/search.rs", "pub fn run() -> u8 { 1 }\n"),
    ]);
    assert!(!msgs.iter().any(|m| m.contains("duplicate")), "{msgs:?}");
}
