// an associated type named through its trait goes to the trait's own
// declaration: a binding in the bound (`Service<Req, Response = R>`) and the
// last segment of `<T as Service<Req>>::Error`.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    (
        "src/lib.rs",
        "pub mod svc;\npub mod user;\npub mod other;\n",
    ),
    (
        "src/svc.rs",
        "pub trait Service<R> {\n    type Response;\n    type Error;\n}\n",
    ),
    (
        "src/other.rs",
        "pub trait Service<R> {\n    type Response;\n}\n",
    ),
    (
        "src/user.rs",
        "use crate::svc::Service;\n\
fn a<S: Service<u8, Response = u8>>(_s: S) {}\n\
fn b<S: Service<u8>>() where <S as Service<u8>>::Error: Send {}\n\
fn c<S: Iterator<Item = u8>>(_s: S) {}\n",
    ),
];

#[test]
fn a_binding_name_goes_to_the_traits_type() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/user.rs", "Service<u8, |Response = u8>"),
        vec![("src/svc.rs".to_string(), 2)]
    );
}

#[test]
fn the_last_segment_after_as_goes_to_the_traits_type() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/user.rs", "as Service<u8>>::|Error"),
        vec![("src/svc.rs".to_string(), 3)]
    );
}

#[test]
fn an_outside_trait_has_no_declaration_here() {
    let p = Proj::new(FILES);
    assert!(p.goto("src/user.rs", "Iterator<|Item = u8>").is_empty());
}
