// a trait member reached as `T::make()` or `S::Error::error_io` through a type
// parameter bound or an associated type is used, though no impl is named.
use cortex_core::index::Index;
use cortex_core::Engine;

fn count(src: &str, name: &str) -> usize {
    let mut engine = Engine::new();
    engine.load_files(vec![("src/lib.rs".to_string(), src.to_string())]);
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap();
    Index::new(engine.graph()).resolve_all().use_count(&def)
}

#[test]
fn type_param_path_reaches_the_trait_default_method() {
    let src = "pub trait Maker { fn make() -> Self where Self: Sized; fn fresh() -> Self where Self: Sized { Self::make() } }\n\
               pub fn build<T: Maker>() -> T { T::fresh() }\n";
    assert_eq!(count(src, "fresh"), 1);
}

#[test]
fn associated_type_path_reaches_the_trait_member() {
    let src = "pub trait Err { fn io() -> Self where Self: Sized { loop {} } fn cfg() -> Self where Self: Sized { loop {} } }\n\
               pub trait Sink { type Error: Err; }\n\
               pub fn run<S: Sink>() -> S::Error { S::Error::io() }\n";
    assert_eq!(count(src, "io"), 1);
    assert_eq!(count(src, "cfg"), 0);
}

#[test]
fn unrelated_path_does_not_count() {
    let src = "pub trait Maker { fn fresh() -> Self where Self: Sized { loop {} } }\n\
               pub fn build() { Missing::fresh(); }\n";
    assert_eq!(count(src, "fresh"), 0);
}

#[test]
fn concrete_type_sharing_the_assoc_name_does_not_steal_the_use() {
    let src = "pub trait Err { fn io() -> Self where Self: Sized { loop {} } }\n\
               pub trait Sink { type Error: Err; }\n\
               pub struct Error;\n\
               impl Error { fn io() -> Error { Error } }\n\
               pub fn run<S: Sink>() -> S::Error { S::Error::io() }\n";
    let mut engine = Engine::new();
    engine.load_files(vec![("src/lib.rs".to_string(), src.to_string())]);
    let res = Index::new(engine.graph()).resolve_all();
    let trait_io = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "io" && d.container.as_deref() == Some("Err"))
        .unwrap();
    assert_eq!(res.use_count(&trait_io), 1);
}
