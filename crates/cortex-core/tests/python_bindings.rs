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
fn import_binds_module_name_without_unresolved_diagnostic() {
    let msgs = messages("import os\nprint(os.getpid())\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn dotted_import_binds_top_level_package_name() {
    let msgs = messages("import a.b\na.b.f()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn aliased_import_binds_the_alias_name() {
    let msgs = messages("import x as y\ny.f()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn aliased_import_does_not_bind_the_original_name() {
    // only `y` is bound, so using `x` is still a real problem
    let msgs = messages("import x as y\nx.f()\n");
    assert_eq!(msgs, vec!["unresolved reference `x`".to_string()]);
}

#[test]
fn stdlib_import_in_otherwise_fine_file_yields_no_diagnostics() {
    let src =
        "import os\n\ndef helper():\n    return os.getpid()\n\ndef main():\n    return helper()\n";
    let msgs = messages(src);
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn truly_unknown_name_is_still_reported_next_to_an_import() {
    let msgs = messages("import os\nos.getpid()\nghost()\n");
    assert_eq!(msgs, vec!["unresolved reference `ghost`".to_string()]);
}
