// a macro invoked by name (`prefix!(..)`) lives in the macro namespace: it
// never lands on a function or method of that name (ripgrep globset: a test
// macro `prefix!` next to `fn prefix(&self)`; just: `test!` next to `fn test`).
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "\
pub struct G;
impl G {
    pub fn prefix(&self) -> u8 { 0 }
}

fn test(x: u8) -> u8 { x }

macro_rules! prefix {
    ($a:expr) => { $a };
}

fn user() {
    prefix!(1);
    test!(2);
}
";

fn project() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", LIB),
    ])
}

#[test]
fn a_macro_call_skips_a_same_named_method() {
    let got = project().goto("src/lib.rs", "    |prefix!(1);");
    assert!(got.iter().all(|(_, line)| *line != 3), "{got:?}");
}

#[test]
fn a_macro_call_skips_a_same_named_function() {
    let got = project().goto("src/lib.rs", "    |test!(2);");
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_plain_call_still_reaches_the_function() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "fn test(x: u8) -> u8 { x }\nfn u() { test(1); }\n",
        ),
    ]);
    assert_eq!(
        p.goto("src/lib.rs", "{ |test(1)"),
        vec![("src/lib.rs".to_string(), 1)]
    );
}
