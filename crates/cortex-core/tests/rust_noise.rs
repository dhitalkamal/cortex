// rust names cortex cannot see the definition of, but which are fine: types
// imported from crates outside the project, generic type parameters, the
// inferred `_` type and `Self`. none of them may be reported unresolved, while
// real mistakes (an unused import, a generic used outside its item) still are.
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
fn external_crate_import_binds_the_imported_name() {
    let msgs = messages(
        "use serde_json::Value;\nuse ropey::Rope;\n\
         pub fn size(v: Value) -> usize { let r = Rope::new(); r.len_bytes() + v.to_string().len() }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn unused_external_import_is_still_reported() {
    let msgs = messages("use serde_json::Value;\npub fn size() -> usize { 0 }\n");
    assert_eq!(msgs, vec!["unused import `Value`".to_string()]);
}

#[test]
fn generic_type_params_are_bound_in_their_item() {
    let msgs = messages(
        "pub fn first<T: Clone>(xs: &[T]) -> T { xs[0].clone() }\n\
         pub struct Wrap<T> { inner: T }\n\
         impl<T> Wrap<T> {\n    pub fn get(&self) -> &T { &self.inner }\n}\n\
         pub trait Make<U> { fn make(&self) -> U; }\n\
         pub enum Either<L, R> { Left(L), Right(R) }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn generic_param_does_not_leak_out_of_its_item() {
    let msgs = messages("pub fn a<T>(x: T) -> T { x }\npub fn b(y: T) {}\n");
    assert_eq!(
        msgs,
        vec!["unresolved type `T`".to_string()],
        "only b's T is wrong"
    );
}

#[test]
fn inferred_underscore_and_self_types_are_not_unresolved() {
    let msgs = messages(
        "pub struct Counter { n: u32 }\n\
         impl Counter {\n    pub fn new() -> Self { Self { n: 0 } }\n}\n\
         pub fn evens(xs: &[u32]) -> usize { let v: Vec<_> = xs.iter().filter(|x| *x % 2 == 0).collect(); v.len() }\n",
    );
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
