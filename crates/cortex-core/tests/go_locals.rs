// go local declarations: names declared inside a function body (short
// declarations, var, range, type switch, if init) bind in their scope, so
// using them is not an unresolved reference. a call argument is not a
// reference site, so uses here are call receivers, selector operands,
// returns and call targets. predeclared identifiers are not handled yet, so
// every assertion filters to messages that mention the names under test.
use cortex_core::Engine;

// open a go file and return the diagnostic messages that mention any of
// the given names (as a backtick-quoted name)
fn about(src: &str, names: &[&str]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("x.go", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .filter(|m| names.iter().any(|n| m.contains(&format!("`{n}`"))))
        .collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn short_decl_binds_for_later_use() {
    let src = "func f() int {\n\
\tx := 1\n\
\treturn x\n\
}\n";
    assert_eq!(about(src, &["x"]), none());
}

#[test]
fn multi_name_short_decl_binds_every_name() {
    let src = "func g() (int, int) { return 1, 2 }\n\
func f() int {\n\
\ta, b := g()\n\
\ta.Do()\n\
\treturn b\n\
}\n";
    assert_eq!(about(src, &["a", "b"]), none());
}

#[test]
fn var_with_type_binds() {
    let src = "func f() {\n\
\tvar x T\n\
\tx.Run()\n\
}\n";
    assert_eq!(about(src, &["x"]), none());
}

#[test]
fn var_with_value_binds() {
    let src = "func f() int {\n\
\tvar x = 5\n\
\treturn x\n\
}\n";
    assert_eq!(about(src, &["x"]), none());
}

#[test]
fn multi_name_var_binds_every_name() {
    let src = "func f() int {\n\
\tvar a, b int\n\
\ta = 1\n\
\treturn b\n\
}\n";
    assert_eq!(about(src, &["a", "b"]), none());
}

#[test]
fn grouped_var_block_binds_every_name() {
    let src = "func f() int {\n\
\tvar (\n\
\t\tp int\n\
\t\tq = 2\n\
\t)\n\
\tp.Do()\n\
\treturn q\n\
}\n";
    assert_eq!(about(src, &["p", "q"]), none());
}

#[test]
fn range_key_and_value_bind() {
    let src = "func f(m map[string]T) {\n\
\tfor k, v := range m {\n\
\t\tv.Run()\n\
\t\t_ = k.name\n\
\t}\n\
}\n";
    assert_eq!(about(src, &["k", "v"]), none());
}

#[test]
fn range_index_only_binds() {
    let src = "func f(xs []T) int {\n\
\tfor i := range xs {\n\
\t\treturn i\n\
\t}\n\
\treturn 0\n\
}\n";
    assert_eq!(about(src, &["i"]), none());
}

#[test]
fn range_blank_key_value_binds() {
    let src = "func f(xs []T) {\n\
\tfor _, v := range xs {\n\
\t\tv.Run()\n\
\t}\n\
}\n";
    assert_eq!(about(src, &["v"]), none());
}

#[test]
fn type_switch_variable_binds_in_case() {
    let src = "func f(x any) int {\n\
\tswitch v := x.(type) {\n\
\tcase int:\n\
\t\treturn v\n\
\t}\n\
\treturn 0\n\
}\n";
    assert_eq!(about(src, &["v"]), none());
}

#[test]
fn if_init_variable_binds() {
    let src = "func f() {\n\
\tif x := g(); x != nil {\n\
\t\tx.Run()\n\
\t}\n\
}\n";
    assert_eq!(about(src, &["x"]), none());
}

#[test]
fn local_used_as_call_target_binds() {
    let src = "func f() int {\n\
\th := func() int { return 1 }\n\
\treturn h()\n\
}\n";
    assert_eq!(about(src, &["h"]), none());
}

#[test]
fn local_selector_operand_binds() {
    let src = "func f() int {\n\
\tcfg := load()\n\
\treturn cfg.size\n\
}\n";
    assert_eq!(about(src, &["cfg"]), none());
}

#[test]
fn local_of_another_function_is_still_unresolved() {
    // `x` is local to f only, so the use inside h is a real problem
    let src = "func f() int {\n\
\tx := 1\n\
\treturn x\n\
}\n\
func h() int { return x }\n";
    assert_eq!(
        about(src, &["x"]),
        vec!["unresolved reference `x`".to_string()]
    );
}

#[test]
fn local_in_inner_block_is_not_visible_after_it() {
    // `y` lives in the if body only, so the later return is unresolved
    let src = "func f(c bool) int {\n\
\tif c {\n\
\t\ty := 1\n\
\t\ty.Do()\n\
\t}\n\
\treturn y\n\
}\n";
    assert_eq!(
        about(src, &["y"]),
        vec!["unresolved reference `y`".to_string()]
    );
}
