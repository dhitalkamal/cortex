// a lifetime goes to the generic parameter list that declares it: the
// innermost item (or impl) naming it wins; on the declaration it stays put.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const SRC: &str = "pub struct Alias<'src, T = &'src str>(&'src T);\n\
impl<'run, 'src> Alias<'src, u8> {\n\
    fn go<'a>(&self, x: &'a str) -> &'a str { x }\n\
    fn keep(&self, t: &'src u8) -> &'src u8 { t }\n\
}\n\
fn free<'src>(x: &'src u8) -> &'src u8 { x }\n";

fn proj() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", SRC),
    ])
}

#[test]
fn a_use_goes_to_the_enclosing_declaration() {
    let p = proj();
    let l = |line| vec![("src/lib.rs".to_string(), line)];
    assert_eq!(p.goto("src/lib.rs", "T = &'|src str"), l(1));
    assert_eq!(p.goto("src/lib.rs", "x: &'|a str"), l(3));
    // the impl's own parameter, not the struct's
    assert_eq!(p.goto("src/lib.rs", "t: &'|src u8"), l(2));
    assert_eq!(p.goto("src/lib.rs", "-> &'|src u8 { t }"), l(2));
    // a free fn's own list
    assert_eq!(
        p.goto("src/lib.rs", "x: &'|src u8) -> &'src u8 { x }"),
        l(6)
    );
}

#[test]
fn a_declaration_goes_to_itself() {
    let p = proj();
    assert_eq!(
        p.goto("src/lib.rs", "Alias<'|src, T"),
        vec![("src/lib.rs".to_string(), 1)]
    );
}

#[test]
fn an_undeclared_lifetime_goes_nowhere() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "fn f(x: &'static str) -> &'static str { x }\n",
        ),
    ]);
    assert!(p.goto("src/lib.rs", "&'|static str)").is_empty());
}
