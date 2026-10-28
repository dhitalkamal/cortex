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
