// a method called on a tuple value goes to the impl for a tuple of that
// arity; an element taken out of `self` by destructuring is typed by the
// impl's tuple type, so its method is the bound trait's.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    ("src/lib.rs", "pub mod tr;\npub mod tup;\n"),
    (
        "src/tr.rs",
        "pub trait Layer<S> {\n    fn layer(&self, s: S);\n}\n",
    ),
    (
        "src/tup.rs",
        "use crate::tr::Layer;\n\
impl<S, A, B> Layer<S> for (A, B)\nwhere\n    A: Layer<S>,\n    B: Layer<S>,\n{\n\
\x20   fn layer(&self, s: S) {\n        let (a, b) = self;\n        a.layer(s);\n        b.layer(s);\n    }\n}\n\
impl<S, A, B, C> Layer<S> for (A, B, C)\nwhere\n    A: Layer<S>,\n    B: Layer<S>,\n    C: Layer<S>,\n{\n\
\x20   fn layer(&self, s: S) {\n        let (a, b, c) = self;\n        (b, c).layer(s);\n        a.layer(s);\n    }\n}\n",
    ),
];

#[test]
fn a_tuple_value_goes_to_the_impl_of_its_arity() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/tup.rs", "(b, c).la|yer(s)"),
        vec![("src/tup.rs".to_string(), 7)]
    );
}

#[test]
fn a_destructured_element_goes_to_the_bound_trait() {
    let p = Proj::new(FILES);
    assert_eq!(
        p.goto("src/tup.rs", "a.la|yer(s);\n        b.layer"),
        vec![("src/tr.rs".to_string(), 2)]
    );
    assert_eq!(
        p.goto("src/tup.rs", "a.la|yer(s);\n    }\n}\n"),
        vec![("src/tr.rs".to_string(), 2)]
    );
}
