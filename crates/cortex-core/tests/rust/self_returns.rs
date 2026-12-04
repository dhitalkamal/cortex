// `-> Self` return types and deterministic inference. Found by cortex-bench on
// axum: `Router::new().route(..)` typed as "Self" or "Router" depending on
// HashMap iteration order, so `.merge` on it resolved only in some loads.
use cortex_core::Engine;

const ROUTER: &str = "pub struct Router;\n\
impl Router {\n\
\x20   pub fn new() -> Self { Router }\n\
\x20   pub fn route(self) -> Self { self }\n\
\x20   pub fn merge(self, other: Router) -> Self { self }\n\
}\n";

// another type with a same-named method, so a by-name fallback has a choice
const DECOY: &str = "pub struct Other;\n\
impl Other {\n\
\x20   pub fn route(self) -> Other { self }\n\
}\n";

const USE: &str = "use crate::router::Router;\n\
fn f() {\n\
\x20   let one = Router::new().route();\n\
\x20   one.merge(Router::new());\n\
}\n";

fn load() -> (Engine, u32) {
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/router.rs".into(), ROUTER.into()),
        ("src/other.rs".into(), DECOY.into()),
        ("src/lib.rs".into(), USE.into()),
    ]);
    let f = e.id_of("src/lib.rs").unwrap();
    (e, f)
}

#[test]
fn self_return_type_is_the_impl_type() {
    let mut e = Engine::new();
    let src = format!("{ROUTER}fn f() {{ let r = Router::new(); r.merge(Router::new()); }}\n");
    let file = e.open("src/lib.rs", &src);
    let at = src.find("r.merge").unwrap();
    assert_eq!(e.type_of(file, "r", at).as_deref(), Some("Router"));
}

#[test]
fn self_flows_through_a_builder_chain() {
    let (e, f) = load();
    let at = USE.find("one.merge").unwrap();
    assert_eq!(e.type_of(f, "one", at).as_deref(), Some("Router"));
    let call = at + "one.".len();
    let target = e.resolve_method_call(f, call);
    assert_eq!(target.len(), 1, "{target:?}");
    assert_eq!(target[0].container.as_deref(), Some("Router"));
}

#[test]
fn inference_is_identical_across_fresh_engines() {
    // each Engine gets new HashMap seeds; the answer must not depend on them
    let at = USE.find("one.merge").unwrap();
    let answers: Vec<Option<String>> = (0..24)
        .map(|_| {
            let (e, f) = load();
            e.type_of(f, "one", at)
        })
        .collect();
    assert!(answers.windows(2).all(|w| w[0] == w[1]), "{answers:?}");
}

// `Arc::new` names a type cortex has not indexed (std). The fallback must not
// borrow `new` from an unrelated in-repo type: with `-> Self` now resolved,
// that would type `started` as Unknown and send `.clone()` to Unknown::clone.
#[test]
fn a_named_container_never_borrows_another_types_function() {
    let src = "pub struct Unknown;\n\
impl Unknown {\n\
\x20   pub fn new() -> Self { Unknown }\n\
}\n\
impl Clone for Unknown {\n\
\x20   fn clone(&self) -> Self { Unknown }\n\
}\n\
fn f() {\n\
\x20   let started = Arc::new(1);\n\
\x20   started.clone();\n\
}\n";
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", src);
    let at = src.find("started.clone").unwrap();
    assert_eq!(e.type_of(file, "started", at), None);
    assert!(e
        .resolve_method_call(file, at + "started.".len())
        .is_empty());
}

// a module-qualified call still finds the free function's return type
#[test]
fn a_module_path_still_falls_back_to_a_free_function() {
    let src = "pub struct Config;\n\
pub fn make() -> Config { Config }\n\
fn f() {\n\
\x20   let c = util::make();\n\
\x20   c.clone();\n\
}\n";
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", src);
    let at = src.find("c.clone").unwrap();
    assert_eq!(e.type_of(file, "c", at).as_deref(), Some("Config"));
}
