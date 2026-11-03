// misc rust name-space rules: trait default methods are members, an inline
// `mod tests` has its own names, a `mod x;` does not shadow a value import
// `x`, and a glob import of something we cannot see can supply any name.
use cortex_core::Engine;

fn messages(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(files.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect());
    engine.diagnostics().into_iter().map(|d| d.message).collect()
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
        ("src/lib.rs", "mod hostname;\npub use self::hostname::hostname;\n"),
        ("src/hostname.rs", "pub fn hostname() -> u8 { 1 }\n"),
        ("src/main.rs", "mod hostname;\nuse hostname::hostname;\nfn main() { hostname(); }\n"),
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
