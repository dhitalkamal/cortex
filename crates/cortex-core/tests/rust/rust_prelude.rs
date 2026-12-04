// rust names that are always in scope (the prelude's Fn traits and drop) and
// associated type names (`Item = u32`, `type Out;`) are not unresolved.
use cortex_core::Engine;

// the diagnostic messages for one file's source.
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
fn prelude_fn_traits_and_drop_are_in_scope() {
    let msgs = messages(
        "pub fn apply(_f: &dyn Fn(u8) -> u8, g: Box<dyn FnMut()>, h: Box<dyn FnOnce()>) {\n\
         \x20   drop(g);\n\
         \x20   drop(h);\n\
         }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn associated_type_names_are_not_type_references() {
    let msgs = messages(
        "pub fn evens() -> impl Iterator<Item = u32> { (0..10u32).step_by(2) }\n\
         pub fn boxed() -> Box<dyn Iterator<Item = u8>> { Box::new(std::iter::empty()) }\n\
         pub trait Source { type Out; fn get(&self) -> Self::Out; }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn every_2021_prelude_trait_is_in_scope() {
    let msgs = messages(
        "pub fn a<T: AsRef<str> + AsMut<str> + Unpin + ToOwned>(_t: T) {}\n\
         pub fn b<T: TryFrom<u8> + TryInto<u8> + FromIterator<u8> + Extend<u8>>(_t: T) {}\n\
         pub fn c<I: DoubleEndedIterator + ExactSizeIterator>(_i: I) {}\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
