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
fn module_scope_walrus_binds_its_name() {
    let src = "def compute():\n    return 5\n\nif (n := compute()) > 1:\n    n.bit_length()\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn function_scope_walrus_binds_its_name() {
    let src = "def compute():\n    return 5\n\ndef run():\n    if (n := compute()) > 1:\n        n.bit_length()\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn walrus_in_comprehension_condition_binds_its_name() {
    let src = "def compute(x):\n    return x\n\nitems = [1, 2]\nout = [y.real for x in items if (y := compute(x)) > 0]\nout.append(1)\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn name_not_bound_by_walrus_is_still_reported() {
    let src = "def compute():\n    return 5\n\nif (n := compute()) > 1:\n    n.bit_length()\n    other.real\n";
    let msgs = messages(src);
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert!(msgs[0].contains("other"), "{msgs:?}");
}
