// explain: inherits edges give supertypes on the sub and subtypes on the base.
#[path = "common/explain.rs"]
mod ex;

use ex::{explain_of, id, link};

const TS: &str = "export class Base {}\nexport class Sub extends Base {}\n";
const RS: &str = "pub trait Shape {}\npub struct Sq;\nimpl Shape for Sq {}\n";

#[test]
fn ts_extends_gives_supertypes_on_the_sub() {
    let got = explain_of(&[("src/h.ts", TS)], &id("src/h.ts#Sub@2")).unwrap();
    assert_eq!(
        got.supertypes,
        vec![link(
            "src/h.ts#Base@1",
            "class",
            "inherits",
            "exact",
            ("src/h.ts", 2, 26)
        )]
    );
    assert!(got.subtypes.is_empty());
}

#[test]
fn ts_extends_gives_subtypes_on_the_base() {
    let got = explain_of(&[("src/h.ts", TS)], &id("src/h.ts#Base@1")).unwrap();
    assert_eq!(
        got.subtypes,
        vec![link(
            "src/h.ts#Sub@2",
            "class",
            "inherits",
            "exact",
            ("src/h.ts", 2, 26)
        )]
    );
    assert!(got.supertypes.is_empty());
}

#[test]
fn rust_trait_impl_gives_supertypes_on_the_type_and_subtypes_on_the_trait() {
    let sq = explain_of(&[("a.rs", RS)], &id("a.rs#Sq@2")).unwrap();
    assert_eq!(
        sq.supertypes,
        vec![link(
            "a.rs#Shape@1",
            "trait",
            "inherits",
            "exact",
            ("a.rs", 3, 6)
        )]
    );
    let shape = explain_of(&[("a.rs", RS)], &id("a.rs#Shape@1")).unwrap();
    assert_eq!(
        shape.subtypes,
        vec![link(
            "a.rs#Sq@2",
            "struct",
            "inherits",
            "exact",
            ("a.rs", 3, 6)
        )]
    );
}
