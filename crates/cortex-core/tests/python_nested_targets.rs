// a for / assignment / with target is a binding however deeply it is
// destructured: `for i, (a, b) in ..` binds a and b too.
use cortex_core::Engine;

fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("m.py", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn nested_tuple_in_for_target_binds_its_names() {
    let src = "def run(items):\n    for idx, (loader, srcobj) in enumerate(items):\n        print(idx, loader, srcobj)\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn nested_tuple_in_comprehension_target_binds_its_names() {
    let src = "def run(items):\n    return [a + b for i, (a, b) in items]\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn nested_tuple_assignment_and_star_bind_their_names() {
    let src = "def run(x):\n    (a, b), *rest = x\n    return a, b, rest\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn attribute_and_subscript_targets_do_not_bind() {
    let src = "def run(o, d):\n    o.x, d[0] = 1, 2\n    return missing\n";
    let msgs = messages(src);
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert!(msgs[0].contains("missing"));
}
