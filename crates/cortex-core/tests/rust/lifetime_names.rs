// a lifetime (`'run`) is its own namespace: it never names an item, even one
// spelled the same (just has `fn run` and a `'run` lifetime). Before, the
// identifier inside the lifetime was captured as a plain reference.
use cortex_core::Engine;

const SRC: &str = "pub fn run() {}\n\
pub struct Asts<'run> {\n\
\x20   pub map: &'run str,\n\
}\n\
pub fn go() { run(); }\n\
pub fn outer() {}\n\
pub fn spin() { 'outer: loop { break 'outer; } }\n";

fn engine() -> Engine {
    let mut e = Engine::new();
    e.load_files(vec![("src/lib.rs".into(), SRC.into())]);
    e
}

#[test]
fn a_lifetime_is_not_a_reference() {
    let e = engine();
    let f = e.id_of("src/lib.rs").unwrap();
    let at = SRC.find("'run str").unwrap() + 1;
    let hit = e.graph().symbol_at(f, at);
    assert!(hit.is_none(), "{hit:?}");
}

#[test]
fn the_function_lists_only_its_call() {
    let e = engine();
    let run = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "run")
        .unwrap();
    assert_eq!(e.graph().usages(&run).len(), 1);
}

// a loop label is the same: `break 'outer` never uses `fn outer`
#[test]
fn a_loop_label_is_not_a_use() {
    let e = engine();
    let outer = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "outer")
        .unwrap();
    assert!(e.graph().usages(&outer).is_empty());
}
