// python functions stored in a variable, dict, list or other value position
// count as used, so no unused-function diagnostic is raised for them.
use cortex_core::Engine;

// true if some diagnostic flags `name` as unused (backticked to avoid
// matching the substring "used" in unrelated names).
fn has_unused(engine: &Engine, name: &str) -> bool {
    let needle = format!("`{name}`");
    engine
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("unused") && d.message.contains(&needle))
}

// every diagnostic message, for whole-value assertions
fn all_messages(engine: &Engine) -> Vec<String> {
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

// checks `name` is not flagged unused on open nor in whole-program mode.
fn assert_not_unused_both_modes(src: &str, name: &str) {
    let mut opened = Engine::new();
    opened.open("m.py", src);
    assert!(
        !has_unused(&opened, name),
        "open: {:?}",
        all_messages(&opened)
    );
    let mut loaded = Engine::new();
    loaded.load_files(vec![("m.py".to_string(), src.to_string())]);
    assert!(
        !has_unused(&loaded, name),
        "load: {:?}",
        all_messages(&loaded)
    );
}

// wraps a body in a def whose nested functions are named in `defs`.
fn nested(defs: &[&str], body: &str) -> String {
    let mut src = String::from("def run(flag):\n");
    for d in defs {
        src.push_str(&format!("    def {d}():\n        pass\n"));
    }
    for line in body.lines() {
        src.push_str(&format!("    {line}\n"));
    }
    src
}

// core shapes

#[test]
fn function_as_dict_value_is_not_unused() {
    let src = nested(&["on_a"], "handlers = {\"a\": on_a}\nreturn handlers");
    assert_not_unused_both_modes(&src, "on_a");
}

#[test]
fn function_assigned_to_variable_is_not_unused() {
    let src = nested(&["on_b"], "h = on_b\nreturn h");
    assert_not_unused_both_modes(&src, "on_b");
}

#[test]
fn function_in_list_is_not_unused() {
    let src = nested(&["on_c"], "fs = [on_c]\nreturn fs");
    assert_not_unused_both_modes(&src, "on_c");
}

// harder shapes

#[test]
fn functions_in_assigned_tuple_are_not_unused() {
    let src = nested(&["on_d", "on_e"], "t = (on_d, on_e)\nreturn t");
    assert_not_unused_both_modes(&src, "on_d");
    assert_not_unused_both_modes(&src, "on_e");
}

#[test]
fn function_in_set_is_not_unused() {
    let src = nested(&["on_f"], "s = {on_f}\nreturn s");
    assert_not_unused_both_modes(&src, "on_f");
}

#[test]
fn function_in_annotated_assignment_is_not_unused() {
    let src = nested(&["on_g"], "h: Callable = on_g\nreturn h");
    assert_not_unused_both_modes(&src, "on_g");
}

#[test]
fn function_as_dict_call_keyword_is_not_unused() {
    let src = nested(&["on_h"], "d = dict(a=on_h)\nreturn d");
    assert_not_unused_both_modes(&src, "on_h");
}

#[test]
fn function_in_nested_dict_value_is_not_unused() {
    let src = nested(&["on_n"], "d = {\"a\": {\"b\": on_n}}\nreturn d");
    assert_not_unused_both_modes(&src, "on_n");
}

#[test]
fn several_functions_in_one_list_are_not_unused() {
    let src = nested(&["f1", "f2", "f3"], "fs = [f1, f2, f3]\nreturn fs");
    assert_not_unused_both_modes(&src, "f1");
    assert_not_unused_both_modes(&src, "f2");
    assert_not_unused_both_modes(&src, "f3");
}

#[test]
fn functions_in_conditional_expression_are_not_unused() {
    let src = nested(&["on_i", "on_j"], "h = on_i if flag else on_j\nreturn h");
    assert_not_unused_both_modes(&src, "on_i");
    assert_not_unused_both_modes(&src, "on_j");
}

#[test]
fn function_in_chained_assignment_is_not_unused() {
    let src = nested(&["on_k"], "x = y = on_k\nreturn x, y");
    assert_not_unused_both_modes(&src, "on_k");
}

#[test]
fn function_in_lambda_body_is_not_unused() {
    let src = nested(&["on_p"], "g = lambda: on_p\nreturn g");
    assert_not_unused_both_modes(&src, "on_p");
}

#[test]
fn function_as_default_parameter_value_is_not_unused() {
    let src = "\
def outer():
    def on_l():
        pass
    def f(cb=on_l):
        return cb
    return f
";
    assert_not_unused_both_modes(src, "on_l");
}

#[test]
fn function_used_as_decorator_is_not_unused() {
    let src = "\
def outer():
    def on_m(fn):
        return fn
    @on_m
    def target():
        pass
    return target
";
    assert_not_unused_both_modes(src, "on_m");
}

#[test]
fn unreferenced_function_beside_stored_one_is_still_unused() {
    let src = nested(&["kept", "orphan"], "h = {\"a\": kept}\nreturn h");
    let mut engine = Engine::new();
    engine.load_files(vec![("m.py".to_string(), src)]);
    assert!(has_unused(&engine, "orphan"), "{:?}", all_messages(&engine));
    assert!(!has_unused(&engine, "kept"), "{:?}", all_messages(&engine));
}
