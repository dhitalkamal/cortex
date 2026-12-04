// a function defined once per branch of an if/elif/else (or try/except) is one
// name with alternative bodies: a call reaches whichever branch ran, so none of
// them is unused. defs in one straight line still rebind (the later one wins).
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
fn defs_in_if_elif_else_branches_are_all_used() {
    let src = r#"def outer(n):
    if n == 1:
        def convert(v):
            return v
    elif n == 2:
        def convert(v):
            return (v,)
    else:
        def convert(v):
            return [v]
    return convert(n)
"#;
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn defs_in_try_except_are_all_used() {
    let src = r#"def outer():
    try:
        def load(p):
            return p
    except ImportError:
        def load(p):
            return [p]
    return load('x')
"#;
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn straight_line_redefinition_still_flags_the_shadowed_one() {
    let src = r#"def outer():
    def helper():
        return 1
    def helper():
        return 2
    return helper()
"#;
    let got = messages(src);
    assert!(
        got.iter().any(|m| m.contains("unused function `helper`")),
        "{got:?}"
    );
}

#[test]
fn unreferenced_branch_defs_are_not_hidden_when_name_differs() {
    let src = r#"def outer(n):
    if n:
        def a():
            return 1
    else:
        def b():
            return 2
    return a()
"#;
    let got = messages(src);
    assert!(
        got.iter().any(|m| m.contains("unused function `b`")),
        "{got:?}"
    );
}
