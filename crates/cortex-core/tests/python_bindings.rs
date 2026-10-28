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

#[test]
fn from_import_binds_the_name_for_calls_and_attribute_calls() {
    let msgs = messages("from pathlib import Path\nPath(\"a\")\nPath.home()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn aliased_from_import_binds_the_alias_name() {
    let msgs = messages("from x import y as z\nz()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn aliased_from_import_does_not_bind_the_original_name() {
    // only `z` is bound, so using `y` is still a real problem
    let msgs = messages("from x import y as z\ny()\n");
    assert_eq!(msgs, vec!["unresolved reference `y`".to_string()]);
}

#[test]
fn from_import_of_several_names_binds_each() {
    let msgs = messages("from os.path import join, exists\njoin(\"a\")\nexists(\"b\")\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn relative_from_import_of_a_name_binds_it() {
    let msgs = messages("from . import helper\nhelper()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn relative_from_import_from_a_submodule_binds_the_name() {
    let msgs = messages("from .pkg import thing\nthing()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn from_import_of_a_project_defined_name_still_resolves_to_that_definition() {
    let mut engine = Engine::new();
    let a = engine.open("a.py", "def helper() -> int:\n    return 0\n");
    let main = engine.open(
        "main.py",
        "from a import helper\ndef run() -> int:\n    return helper()\n",
    );

    let diags: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(diags, Vec::<String>::new());

    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == main && r.name == "helper")
        .expect("reference not found");
    let targets = engine.graph().resolve(&call);
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].file, a);
    assert_eq!(targets[0].name, "helper");
}

#[test]
fn lambda_parameter_resolves_inside_the_lambda_body() {
    // `sorted` is a builtin the engine does not know, so bind a stand-in via import
    let msgs = messages("from b import sorted, xs\nsorted(xs, key=lambda r: r.status)\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn lambda_with_several_parameters_resolves_each_in_the_body() {
    let msgs = messages("f = lambda a, b: a.x(b)\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn lambda_parameter_with_a_default_value_resolves_in_the_body() {
    let msgs = messages("f = lambda r=1: r.f()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn lambda_star_args_and_kwargs_resolve_in_the_body() {
    let msgs = messages("f = lambda *args, **kw: args.count(kw)\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn lambda_parameter_name_used_outside_the_lambda_is_still_unresolved() {
    // the parameter is scoped to the lambda only
    let msgs = messages("f = lambda r: r.x\nr.y()\n");
    assert_eq!(msgs, vec!["unresolved reference `r`".to_string()]);
}

#[test]
fn def_parameter_resolves_inside_the_function_body() {
    let msgs = messages("def f(x):\n    x.y()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn with_as_name_resolves_in_the_with_body() {
    let msgs = messages(
        "def opener():\n    pass\n\ndef run(p):\n    with opener() as f:\n        f.read()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn with_as_name_resolves_after_the_with_block_in_the_same_function() {
    let msgs = messages(
        "def opener():\n    pass\n\ndef run(p):\n    with opener() as f:\n        pass\n    f.read()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn with_several_items_binds_each_name() {
    let msgs = messages(
        "def a():\n    pass\n\ndef b():\n    pass\n\ndef run():\n    with a() as x, b() as y:\n        x.f()\n        y.g()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn with_tuple_target_binds_each_name() {
    let msgs = messages(
        "def c():\n    pass\n\ndef run():\n    with c() as (u, v):\n        u.f()\n        v.g()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn with_as_name_is_not_visible_in_a_different_function() {
    let msgs = messages(
        "def opener():\n    pass\n\ndef run():\n    with opener() as f:\n        f.read()\n\ndef other():\n    f.read()\n",
    );
    assert_eq!(msgs, vec!["unresolved reference `f`".to_string()]);
}

#[test]
fn module_level_with_as_name_resolves_at_module_scope() {
    let msgs = messages("def opener():\n    pass\n\nwith opener() as f:\n    f.read()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_target_resolves_in_the_loop_body_inside_a_def() {
    let msgs = messages(
        "def items():\n    pass\n\ndef run():\n    for item in items():\n        item.run()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_target_resolves_at_module_level() {
    let msgs = messages("def items():\n    pass\n\nfor item in items():\n    item.run()\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_tuple_target_binds_each_name() {
    let msgs = messages(
        "def pairs():\n    pass\n\ndef run():\n    for k, v in pairs():\n        k.a()\n        v.b()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_target_resolves_after_the_loop_in_the_same_function() {
    let msgs = messages(
        "def items():\n    pass\n\ndef run():\n    for item in items():\n        pass\n    item.run()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn list_comprehension_variable_resolves_in_the_element_expression() {
    let msgs =
        messages("def items():\n    pass\n\ndef run():\n    return [x.name() for x in items()]\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn set_comprehension_variable_resolves_in_the_element_expression() {
    let msgs =
        messages("def items():\n    pass\n\ndef run():\n    return {x.name() for x in items()}\n");
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn dict_comprehension_tuple_variables_resolve_in_key_and_value() {
    let msgs = messages(
        "def pairs():\n    pass\n\ndef run():\n    return {k.a(): v.b() for k, v in pairs()}\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn generator_expression_variable_resolves_in_the_element_expression() {
    let msgs = messages(
        "def items():\n    pass\n\ndef sum(g):\n    pass\n\ndef run():\n    return sum(y.f() for y in items())\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn comprehension_variable_is_not_visible_after_the_comprehension() {
    let msgs = messages(
        "def items():\n    pass\n\ndef run():\n    a = [x.name() for x in items()]\n    x.name()\n",
    );
    assert_eq!(msgs, vec!["unresolved reference `x`".to_string()]);
}

#[test]
fn except_as_name_resolves_in_the_handler_body() {
    let msgs = messages(
        "def work():\n    pass\n\ndef run():\n    try:\n        work()\n    except ValueError as e:\n        e.show()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn except_tuple_of_types_as_name_binds_the_name() {
    let msgs = messages(
        "def work():\n    pass\n\ndef run():\n    try:\n        work()\n    except (A, B) as err:\n        err.show()\n",
    );
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_target_is_not_visible_in_a_different_function() {
    let msgs = messages(
        "def items():\n    pass\n\ndef run():\n    for item in items():\n        item.run()\n\ndef other():\n    item.run()\n",
    );
    assert_eq!(msgs, vec!["unresolved reference `item`".to_string()]);
}

#[test]
fn module_level_with_as_name_does_not_leak_into_another_file() {
    let mut engine = Engine::new();
    engine.open(
        "a.py",
        "def opener():\n    pass\n\nwith opener() as f:\n    f.read()\n",
    );
    engine.open("b.py", "f.read()\n");
    let msgs: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(msgs, vec!["unresolved reference `f`".to_string()]);
}
