// extract of an expression must keep its value, typed languages must read
// written types from the syntax, only function locals become parameters, and
// the create-function quick-fix must match the call's arity.
use cortex_core::intent::Intent;
use cortex_core::Engine;

/// Extract the first occurrence of `sel` in `src` (file `path`); returns the
/// blocker (if any) and the resulting text.
fn extract(path: &str, src: &str, sel: &str) -> (Option<String>, String) {
    let mut engine = Engine::new();
    let file = engine.open(path, src);
    let start = src.find(sel).unwrap();
    let end = start + sel.len();
    let why = engine.extract_blocker(file, start, end);
    engine.apply(Intent::Extract {
        file,
        start,
        end,
        name: "part".into(),
    });
    (why, engine.text(file))
}

/// The create-function fix offered on the first `needle` in `src`.
fn stub_fix(path: &str, src: &str, needle: &str) -> Option<(String, String)> {
    let mut engine = Engine::new();
    let file = engine.open(path, src);
    let byte = src.find(needle).unwrap();
    engine
        .quick_fixes(file, byte)
        .into_iter()
        .find(|f| f.title.starts_with("Create function"))
        .map(|f| (f.title, f.text))
}

#[test]
fn rust_expression_keeps_its_value() {
    let src = "fn f(a: u32, b: u32) -> u32 {\n    let sum = a + b;\n    sum\n}\n";
    let (why, text) = extract("t.rs", src, "a + b");
    assert_eq!(why, None);
    assert!(text.contains("let sum = part(a, b);"), "{text}");
    assert!(
        text.contains("fn part(a: u32, b: u32) -> u32 {\n    a + b\n}"),
        "{text}"
    );
}

#[test]
fn rust_comparison_returns_bool() {
    let src = "fn f(a: u32, b: u32) -> bool {\n    let c = a < b;\n    c\n}\n";
    let (_, text) = extract("t.rs", src, "a < b");
    assert!(
        text.contains("fn part(a: u32, b: u32) -> bool {\n    a < b\n}"),
        "{text}"
    );
}

#[test]
fn rust_expression_of_unknown_type_is_refused() {
    let src = "fn f(a: String, b: &str) -> String {\n    let s = a + b;\n    s\n}\n";
    let (why, text) = extract("t.rs", src, "a + b");
    assert!(why.is_some());
    assert_eq!(text, src);
}

#[test]
fn go_expression_returns_its_value() {
    let src = "package p\n\nfunc f(a int, b int) int {\n\tsum := a + b\n\treturn sum\n}\n";
    let (why, text) = extract("t.go", src, "a + b");
    assert_eq!(why, None);
    assert!(text.contains("sum := part(a, b)"), "{text}");
    assert!(
        text.contains("func part(a int, b int) int {\n    return a + b\n}"),
        "{text}"
    );
}

#[test]
fn ts_primitive_params_have_written_types() {
    let src = "function f(a: number, b: number) {\n  const sum = a + b;\n  return sum;\n}\n";
    let (why, text) = extract("t.ts", src, "a + b");
    assert_eq!(why, None);
    assert!(
        text.contains("function part(a: number, b: number): number {\n    return a + b;\n}"),
        "{text}"
    );
}

#[test]
fn ts_statement_with_primitive_param_extracts() {
    let src = "declare function log(x: number): void;\nfunction f(a: number) {\n  log(a);\n}\n";
    let (why, text) = extract("t.ts", src, "log(a)");
    assert_eq!(why, None);
    assert!(text.contains("function part(a: number)"), "{text}");
}

#[test]
fn python_expression_returns_its_value() {
    let src = "def f(a, b):\n    total = a + b\n    return total\n";
    let (_, text) = extract("t.py", src, "a + b");
    assert!(text.contains("total = part(a, b)"), "{text}");
    assert!(text.contains("def part(a, b):\n    return a + b"), "{text}");
}

#[test]
fn js_expression_returns_its_value() {
    let src = "function f(a, b) {\n  const sum = a + b;\n  return sum;\n}\n";
    let (_, text) = extract("t.js", src, "a + b");
    assert!(
        text.contains("function part(a, b) {\n    return a + b;\n}"),
        "{text}"
    );
}

#[test]
fn python_module_globals_are_not_parameters() {
    let src = "import logging\nlogger = logging.getLogger('x')\n\ndef f(x):\n    logger.info(x)\n";
    let (_, text) = extract("t.py", src, "logger.info(x)");
    assert!(text.contains("    part(x)"), "{text}");
    assert!(text.contains("def part(x):"), "{text}");
}

#[test]
fn go_package_vars_are_not_parameters() {
    let src = "package p\n\nvar g = 1\n\nfunc use(int) {}\n\nfunc f(a int) {\n\tuse(g + a)\n}\n";
    let (_, text) = extract("t.go", src, "use(g + a)");
    assert!(text.contains("func part(a int) {"), "{text}");
}

#[test]
fn a_local_function_counts_as_an_outer_local() {
    let src =
        "function t() {\n  const App = () => 1;\n  const root = 2;\n  render(App, root);\n}\n";
    let (_, text) = extract("t.js", src, "render(App, root)");
    assert!(text.contains("part(App, root);"), "{text}");
    assert!(text.contains("function part(App, root)"), "{text}");
}

#[test]
fn stub_takes_the_calls_arguments_python() {
    let src = "def f(v):\n    probe(v, 3)\n";
    let (_, text) = stub_fix("t.py", src, "probe").unwrap();
    assert!(text.contains("def probe(v, arg2):"), "{text}");
}

#[test]
fn stub_takes_the_calls_arguments_js() {
    let src = "function f(v) {\n  probe(v, 3);\n}\n";
    let (_, text) = stub_fix("t.js", src, "probe").unwrap();
    assert!(text.contains("function probe(v, arg2) {}"), "{text}");
}

#[test]
fn stub_types_known_params_ts() {
    let src = "function f(v: string) {\n  probe(v, 3);\n}\n";
    let (title, text) = stub_fix("t.ts", src, "probe").unwrap();
    assert!(
        text.contains("function probe(v: string, arg2: any) {}"),
        "{text}"
    );
    assert!(title.contains("check parameter types"), "{title}");
}

#[test]
fn stub_types_known_params_go() {
    let src = "package p\n\nfunc f(v string) {\n\tprobe(v)\n}\n";
    let (title, text) = stub_fix("t.go", src, "probe").unwrap();
    assert!(text.contains("func probe(v string) {}"), "{text}");
    assert_eq!(title, "Create function `probe`");
}

#[test]
fn stub_unknown_types_rust_use_generics() {
    let src = "fn f(v: u32) {\n    probe(v, g());\n}\n";
    let (title, text) = stub_fix("t.rs", src, "probe").unwrap();
    assert!(text.contains("fn probe<T1>(v: u32, arg2: T1) {}"), "{text}");
    assert!(title.contains("check parameter types"), "{title}");
}

#[test]
fn stub_zero_args_unchanged() {
    let src = "fn f() {\n    probe();\n}\n";
    let (title, text) = stub_fix("t.rs", src, "probe").unwrap();
    assert!(text.contains("fn probe() {}"), "{text}");
    assert_eq!(title, "Create function `probe`");
}

#[test]
fn rust_inline_does_not_paren_try_expressions() {
    let src = "fn g(x: u32) {}\nfn f() -> Result<(), ()> {\n    let file = h()?;\n    g(file);\n    Ok(())\n}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.rs", src);
    engine.apply(Intent::InlineVariable {
        file,
        byte: src.find("let file").unwrap(),
    });
    assert!(
        engine.text(file).contains("g(h()?);"),
        "{}",
        engine.text(file)
    );
}

#[test]
fn rust_call_with_primitive_return_types_the_function() {
    let src = "fn helper(x: i32) -> i32 { x }\nfn main() -> i32 { helper(10) + helper(20) }\n";
    let (_, text) = extract("t.rs", src, "helper(10) + helper(20)");
    assert!(
        text.contains("fn part() -> i32 {\n    helper(10) + helper(20)\n}"),
        "{text}"
    );
}

#[test]
fn await_in_the_selection_is_refused() {
    let src = "async function f(p) {\n  const r = await p;\n  return r;\n}\n";
    let (why, text) = extract("t.js", src, "await p");
    assert!(why.unwrap().contains("await"));
    assert_eq!(text, src);
}
