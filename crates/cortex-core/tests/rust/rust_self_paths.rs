// `Self::name` inside an impl reaches the impl type's own associated fns and
// consts, in the same impl or another impl block of the type.
use cortex_core::index::Index;
use cortex_core::Engine;

fn counts(src: &str, names: &[&str]) -> Vec<usize> {
    let mut engine = Engine::new();
    engine.load_files(vec![("src/lib.rs".to_string(), src.to_string())]);
    let res = Index::new(engine.graph()).resolve_all();
    names
        .iter()
        .map(|n| {
            let d = engine
                .graph()
                .definitions()
                .into_iter()
                .find(|d| d.name == *n)
                .unwrap();
            res.use_count(&d)
        })
        .collect()
}

#[test]
fn self_path_reaches_assoc_fn_and_const() {
    let src = "pub struct C<'a>(&'a [u8]);\n\
               impl<'a> C<'a> {\n    const MAX: usize = 20;\n    fn from_cow(p: &'a [u8]) -> C<'a> { C(p) }\n    pub fn new(p: &'a [u8]) -> C<'a> { let _b = [0u8; Self::MAX]; Self::from_cow(p) }\n}\n";
    assert_eq!(counts(src, &["from_cow", "MAX"]), vec![1, 1]);
}

#[test]
fn self_path_stays_within_its_own_type() {
    let src = "pub struct A;\npub struct B;\n\
               impl A { fn go() {} fn run() { Self::go(); } }\n\
               impl B { fn go() {} }\n";
    let mut engine = Engine::new();
    engine.load_files(vec![("src/lib.rs".to_string(), src.to_string())]);
    let res = Index::new(engine.graph()).resolve_all();
    let go_b = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "go" && d.container.as_deref() == Some("B"))
        .unwrap();
    assert_eq!(res.use_count(&go_b), 0);
}
