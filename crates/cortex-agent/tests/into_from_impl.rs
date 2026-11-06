// `.into()` on a project type with exactly one `impl From<T> for _` in the
// project lands on that impl's `from` (fd: `process::exit(self.into())`).
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "\
pub enum Code { Ok, Bad }

impl From<Code> for i32 {
    fn from(c: Code) -> Self {
        match c { Code::Ok => 0, Code::Bad => 1 }
    }
}

impl Code {
    pub fn exit(self) -> i32 {
        self.into()
    }
}

pub fn by_param(c: Code) -> i32 {
    c.into()
}

pub enum Two { A }
impl From<Two> for i32 {
    fn from(_: Two) -> Self { 1 }
}
impl From<Two> for u8 {
    fn from(_: Two) -> Self { 2 }
}
pub fn ambiguous(t: Two) -> i32 {
    t.into()
}

pub struct None1;
pub fn none(n: None1) -> i32 {
    n.into()
}
";

fn project() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", LIB),
    ])
}

#[test]
fn self_into_reaches_the_single_from_impl() {
    let got = project().goto("src/lib.rs", "self.|into()");
    assert_eq!(got, vec![("src/lib.rs".to_string(), 4)]);
}

#[test]
fn a_typed_param_into_reaches_it_too() {
    let got = project().goto("src/lib.rs", "c.|into()");
    assert_eq!(got, vec![("src/lib.rs".to_string(), 4)]);
}

#[test]
fn two_from_impls_for_one_type_stay_unanswered() {
    let got = project().goto("src/lib.rs", "t.|into()");
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_type_with_no_from_impl_stays_unanswered() {
    let got = project().goto("src/lib.rs", "n.|into()");
    assert!(got.is_empty(), "{got:?}");
}
