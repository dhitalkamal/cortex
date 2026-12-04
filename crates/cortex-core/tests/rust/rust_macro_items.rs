// a type declared inside a macro call (`pin_project! { pub struct F {..} }`,
// `define_rejection! { pub enum E {..} }`) is a real item the macro emits, so
// uses of it resolve and it is never reported unused.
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
fn types_declared_in_macro_calls_resolve() {
    let msgs = messages(&[
        ("src/lib.rs", "pub mod rejection;\npub mod user;\n"),
        (
            "src/rejection.rs",
            "wrap! {\n    #[derive(Debug)]\n    pub enum BytesRejection { Bad }\n}\n\
             wrap! {\n    pub struct LayeredFuture<S> { inner: S }\n}\n",
        ),
        (
            "src/user.rs",
            "use super::rejection::*;\n\
             pub fn a() -> Option<BytesRejection> { None }\n\
             pub fn b<S>(_f: LayeredFuture<S>) {}\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn fn_pointer_types_in_macro_calls_define_nothing() {
    let msgs = messages(&[(
        "src/lib.rs",
        "wrap! { pub struct F { cb: fn(u8) -> u8 } }\npub fn a(_f: F) {}\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn type_aliases_in_macro_calls_resolve_and_may_repeat() {
    let msgs = messages(&[(
        "src/lib.rs",
        "opaque! { pub type ResponseFuture<S> = Map<S>; }\nopaque! { type Fut = Map<u8>; }\n\
         opaque! { type Fut = Map<u16>; }\npub fn a(_f: ResponseFuture<u8>) {}\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
