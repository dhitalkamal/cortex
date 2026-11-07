// rust method lookup tries a type's inherent methods before its trait
// methods, and a bare call `f()` never names a method at all. goto used to
// list every same-named member: fd `entry.file_type()` reached both the
// inherent fn and `impl Trait for DirEntry`'s, axum's bare `call(..)` in a
// test mod reached two impl methods named `call`.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "\
pub trait Kind {
    fn file_type(&self) -> u8;
    fn make() -> Self;
    fn only(&self);
}
pub struct Entry;
impl Entry {
    pub fn file_type(&self) -> u8 { 1 }
    pub fn make() -> Self { Entry }
    pub fn layer(self) -> Self { self }
    fn chain(self) -> Self { self.layer() }
}
impl Kind for Entry {
    fn file_type(&self) -> u8 { self.file_type() }
    fn make() -> Self { Entry }
    fn only(&self) {}
}
pub trait Layer { fn layer(&self) -> u8; }
impl Layer for Entry { fn layer(&self) -> u8 { 0 } }
pub enum E { V(u8) }
use E::*;
fn read(e: &Entry) {
    e.file_type();
    let _ = Entry::make();
    e.only();
    let _ = V(2);
}
mod tests {
    fn call(x: u8) -> u8 { x }
    struct Svc;
    impl Svc { fn call(&self) {} }
    fn t() {
        call(1);
    }
}
";

fn proj() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"k\"\n"),
        ("src/lib.rs", LIB),
    ])
}

fn at(line: usize) -> Vec<(String, usize)> {
    vec![("src/lib.rs".to_string(), line)]
}

#[test]
fn a_method_call_takes_the_inherent_method() {
    assert_eq!(proj().goto("src/lib.rs", "e.file_t|ype();"), at(8));
}

#[test]
fn a_self_call_takes_the_inherent_method() {
    assert_eq!(proj().goto("src/lib.rs", "self.la|yer() }"), at(10));
}

#[test]
fn a_type_path_call_takes_the_inherent_function() {
    assert_eq!(proj().goto("src/lib.rs", "Entry::ma|ke();"), at(9));
}

#[test]
fn a_trait_only_method_still_resolves() {
    assert_eq!(proj().goto("src/lib.rs", "e.on|ly();"), at(16));
}

#[test]
fn a_bare_call_takes_the_free_function() {
    assert_eq!(proj().goto("src/lib.rs", "ca|ll(1);"), at(29));
}

#[test]
fn a_bare_call_to_an_imported_variant_still_resolves() {
    assert_eq!(proj().goto("src/lib.rs", "let _ = |V(2);"), at(20));
}
