use cortex_core::Engine;

// open a python file and return every diagnostic message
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
fn module_scope_assignment_binds_its_target() {
    let msgs = messages("def make():\n    return 1\n\nctx = make()\nctx.close()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn function_scope_assignment_binds_its_target() {
    let src = "def make():\n    return 1\n\ndef run():\n    ctx = make()\n    ctx.close()\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn tuple_unpacking_binds_every_target() {
    let src = "pair = (1, 2)\na, b = pair\na.real\nb.real\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn starred_unpacking_binds_the_star_target() {
    let src = "items = [1, 2, 3]\nfirst, *rest = items\nfirst.real\nrest.append(1)\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn annotated_assignment_binds_its_target() {
    let src = "x: int = 1\nx.real\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn parenthesized_and_bracketed_targets_bind_every_name() {
    let src = "pair = (1, 2)\n(a, b) = pair\n[c, d] = pair\na.real\nb.real\nc.real\nd.real\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn function_scope_unpacking_binds_every_target() {
    let src = "def run(pair, items):\n    a, b = pair\n    first, *rest = items\n    n: int = 1\n    return a, b, first, rest, n\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn unbound_name_next_to_an_unpack_is_still_reported() {
    let src = "pair = (1, 2)\na, b = pair\nghost.run(a, b)\n";
    let msgs = messages(src);
    assert_eq!(msgs, vec!["unresolved reference `ghost`".to_string()]);
}
