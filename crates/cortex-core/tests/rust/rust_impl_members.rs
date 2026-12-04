// members of trait impls are not module-level names: several impls of one
// type reuse method and associated type names, they do not shadow imports,
// and an impl inside a fn body is not an unused local item.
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
fn separate_trait_impls_may_repeat_member_names() {
    let msgs = messages(
        "pub struct W;\n\
         pub trait A { type Rejection; fn from(x: u8) -> Self; }\n\
         pub trait B { type Rejection; fn from(x: u16) -> Self; }\n\
         impl A for W { type Rejection = u8; fn from(_x: u8) -> Self { W } }\n\
         impl B for W { type Rejection = u16; fn from(_x: u16) -> Self { W } }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn impl_members_do_not_shadow_imports() {
    let msgs = messages(
        "use std::fmt;\nuse std::future::Future;\n\
         pub struct W;\n\
         impl fmt::Display for W {\n    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result { Ok(()) }\n}\n\
         pub trait T { type Future; }\n\
         impl T for W { type Future = Box<dyn Future<Output = ()>>; }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn impl_inside_a_fn_body_is_not_unused() {
    let msgs = messages(
        "pub fn run() {\n    struct L;\n    impl Iterator for L {\n        type Item = u8;\n        fn next(&mut self) -> Option<u8> { None }\n    }\n    for _x in L {}\n}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn cfg_gated_local_fns_are_alternatives() {
    let msgs = messages(
        "pub fn run() -> bool {\n    #[cfg(unix)]\n    fn imp() -> bool { true }\n    #[cfg(not(unix))]\n    fn imp() -> bool { false }\n    imp()\n}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn shadowing_by_a_free_item_is_still_reported() {
    let msgs = messages("use std::fmt::format;\npub fn format() {}\n");
    assert!(msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}
