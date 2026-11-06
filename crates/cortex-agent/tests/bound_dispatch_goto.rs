// a method called on a value whose type is a generic parameter goes to the
// method of the bound trait: through a field, a typed param, and bounds in
// the impl header, the fn header or a where clause. Several bounds keep every
// trait that declares the method; no project trait among the bounds, no answer.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    ("src/lib.rs", "pub mod tr;\npub mod other;\npub mod user;\n"),
    (
        "src/tr.rs",
        "pub trait Layer<S> {\n    fn layer(&self, s: S);\n}\n\
pub trait Named {\n    fn name(&self);\n    fn layer(&self);\n}\n",
    ),
    (
        "src/other.rs",
        "pub struct Thing;\nimpl Thing {\n    pub fn layer(&self) {}\n}\n\
pub trait Layer<S> {\n    fn layer(&self, s: S);\n}\n",
    ),
    (
        "src/user.rs",
        "use crate::tr::{Layer, Named};\n\
pub struct Stack<Inner> {\n    inner: Inner,\n}\n\
impl<S, Inner> Layer<S> for Stack<Inner>\nwhere\n    Inner: Layer<S>,\n{\n\
\x20   fn layer(&self, s: S) {\n        self.inner.layer(s);\n    }\n}\n\
pub struct Holder<T> {\n    t: T,\n}\n\
impl<T: Named> Holder<T> {\n    fn go(&self) {\n        self.t.name();\n    }\n}\n\
pub fn param<L: Layer<u8>>(l: L) {\n    l.layer(1);\n}\n\
pub fn wh<L>(l: L)\nwhere\n    L: Layer<u8>,\n{\n    l.layer(2);\n}\n\
pub fn both<L: Layer<u8> + Named>(l: L) {\n    l.layer(3);\n}\n\
pub fn outside<L: Clone>(l: L) {\n    l.layer(4);\n}\n\
pub fn unbound<L>(l: L) {\n    l.layer(5);\n}\n",
    ),
];

#[test]
fn field_typed_by_an_impl_param_goes_to_the_bound_trait() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/user.rs", "self.inner.la|yer(s)"),
        vec![("src/tr.rs".to_string(), 2)]
    );
}

#[test]
fn field_typed_by_a_param_bound_in_the_impl_header() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/user.rs", "self.t.na|me()"),
        vec![("src/tr.rs".to_string(), 5)]
    );
}

#[test]
fn typed_param_with_an_inline_bound() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/user.rs", "l.la|yer(1)"),
        vec![("src/tr.rs".to_string(), 2)]
    );
}

#[test]
fn typed_param_with_a_where_bound() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/user.rs", "l.la|yer(2)"),
        vec![("src/tr.rs".to_string(), 2)]
    );
}

#[test]
fn every_bound_trait_declaring_the_method_is_kept() {
    let p = Proj::new(FILES);
    let mut got = p.goto("src/user.rs", "l.la|yer(3)");
    got.sort();
    assert_eq!(
        got,
        vec![("src/tr.rs".to_string(), 2), ("src/tr.rs".to_string(), 6)]
    );
}

#[test]
fn bounds_outside_the_project_or_missing_give_nothing() {
    let p = Proj::new(FILES);
    assert!(p.goto("src/user.rs", "l.la|yer(4)").is_empty());
    assert!(p.goto("src/user.rs", "l.la|yer(5)").is_empty());
}
