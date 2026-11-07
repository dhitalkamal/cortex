// extract must not turn module-level names (globals, imports, module fns and
// classes) into parameters: the new function sits at module level and sees
// them. Only locals of the enclosing function, declared before the selection,
// become parameters. Each case also checks the result gains no unresolved name.
use cortex_core::intent::Intent;
use cortex_core::Engine;

/// Unresolved-name messages in the engine's diagnostics, sorted.
fn unresolved(engine: &Engine) -> Vec<String> {
    let mut v: Vec<String> = engine
        .diagnostics()
        .into_iter()
        .filter(|d| d.message.starts_with("unresolved"))
        .map(|d| d.message)
        .collect();
    v.sort();
    v
}

/// Extract `sel` (first occurrence) as `part`; returns the new text and
/// asserts no new unresolved names appear.
fn extract(path: &str, src: &str, sel: &str) -> String {
    let mut engine = Engine::new();
    let file = engine.open(path, src);
    let before = unresolved(&engine);
    let start = src.find(sel).unwrap();
    engine.apply(Intent::Extract {
        file,
        start,
        end: start + sel.len(),
        name: "part".into(),
    });
    let text = engine.text(file);
    assert_ne!(text, src, "extract did nothing");
    let after = unresolved(&engine);
    assert_eq!(before, after, "unresolved names changed:\n{text}");
    text
}

#[test]
fn py_global_logger_is_not_a_param() {
    let src = "import logging\nlogger = logging.getLogger('x')\n\ndef f(x, y):\n    z = x + y\n    logger.info(z, x)\n";
    let t = extract("t.py", src, "logger.info(z, x)");
    assert!(t.contains("def part(z, x):"), "{t}");
}

#[test]
fn py_imported_names_are_not_params() {
    let src =
        "import os\nfrom os import path\n\ndef f(a):\n    b = a\n    return os.join(path, b)\n";
    let t = extract("t.py", src, "os.join(path, b)");
    assert!(t.contains("def part(b):"), "{t}");
}

#[test]
fn py_module_fn_class_const_are_not_params() {
    let src = "LIMIT = 3\n\nclass K:\n    pass\n\ndef g(v):\n    return v\n\ndef f(a):\n    b = a\n    return g(K()) + LIMIT + b\n";
    let t = extract("t.py", src, "g(K()) + LIMIT + b");
    assert!(t.contains("def part(b):"), "{t}");
}

#[test]
fn py_module_global_set_in_a_try_block_is_not_a_param() {
    let src = "try:\n    import json\nexcept ImportError:\n    json = None\n\ndef f(a):\n    b = a\n    return json.dumps(b)\n";
    let t = extract("t.py", src, "json.dumps(b)");
    assert!(t.contains("def part(b):"), "{t}");
}

#[test]
fn py_local_shadowing_a_global_is_a_param() {
    let src = "logger = 1\n\ndef f(a):\n    logger = a\n    print(logger)\n";
    let t = extract("t.py", src, "print(logger)");
    assert!(t.contains("def part(logger):"), "{t}");
}

#[test]
fn py_param_shadowing_a_global_is_a_param() {
    let src = "logger = 1\n\ndef f(logger):\n    print(logger)\n";
    let t = extract("t.py", src, "print(logger)");
    assert!(t.contains("def part(logger):"), "{t}");
}

#[test]
fn py_name_assigned_after_the_selection_is_still_not_a_param_when_global() {
    let src = "total = 0\n\ndef f(a):\n    print(total, a)\n";
    let t = extract("t.py", src, "print(total, a)");
    assert!(t.contains("def part(a):"), "{t}");
}

#[test]
fn py_global_declaration_is_not_a_param() {
    let src = "counter = 0\n\ndef f(a):\n    global counter\n    b = a\n    print(counter, b)\n";
    let t = extract("t.py", src, "print(counter, b)");
    assert!(t.contains("def part(b):"), "{t}");
}

#[test]
fn py_global_assigned_in_the_function_is_not_a_param() {
    let src =
        "logger = None\n\ndef f(a):\n    global logger\n    logger = make(a)\n    logger.info(a)\n";
    let t = extract("t.py", src, "logger.info(a)");
    assert!(t.contains("def part(a):"), "{t}");
}

#[test]
fn py_nonlocal_use_is_refused() {
    let src = "def f():\n    count = 0\n    def inner():\n        nonlocal count\n        count += 1\n        print(count)\n    return inner\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);
    let start = src.find("print(count)").unwrap();
    let why = engine.extract_blocker(file, start, start + "print(count)".len());
    assert!(why.unwrap().contains("nonlocal"));
    engine.apply(Intent::Extract {
        file,
        start,
        end: start + "print(count)".len(),
        name: "part".into(),
    });
    assert_eq!(engine.text(file), src);
}

#[test]
fn py_import_inside_the_function_is_a_param() {
    let src = "def f(a):\n    import os\n    b = a\n    print(os, b)\n";
    let t = extract("t.py", src, "print(os, b)");
    assert!(t.contains("def part(os, b):"), "{t}");
}

#[test]
fn py_loop_with_and_except_bindings_are_params() {
    let src = "def f(items, path):\n    for it in items:\n        with open(path) as fh:\n            try:\n                pass\n            except OSError as err:\n                print(it, fh, err)\n";
    let t = extract("t.py", src, "print(it, fh, err)");
    assert!(t.contains("def part(it, fh, err):"), "{t}");
}

#[test]
fn rs_module_items_are_not_params() {
    let src = "use std::cmp::max;\nconst LIMIT: u32 = 3;\nstatic NAME: &str = \"n\";\nfn show(_s: &str) {}\nfn helper(x: u32) -> u32 { x }\n\nfn f(a: u32) -> u32 {\n    let b: u32 = a;\n    show(NAME);\n    let _c = max(helper(b), LIMIT);\n    a\n}\n";
    let t = extract(
        "t.rs",
        src,
        "show(NAME);\n    let _c = max(helper(b), LIMIT);",
    );
    assert!(t.contains("fn part(b: u32)"), "{t}");
}

#[test]
fn rs_local_shadowing_a_const_is_a_param() {
    let src = "const limit: u32 = 3;\nfn g(x: u32) {}\nfn f() {\n    let limit: u32 = 5;\n    g(limit);\n}\n";
    let t = extract("t.rs", src, "g(limit)");
    assert!(t.contains("fn part(limit: u32)"), "{t}");
}

#[test]
fn go_package_items_and_imports_are_not_params() {
    let src = "package p\n\nimport \"fmt\"\n\nconst K = 2\n\nvar g = 1\n\nfunc h(int) {}\n\nfunc f(a int) {\n\tfmt.Println(g, K, a)\n\th(a)\n}\n";
    let t = extract("t.go", src, "fmt.Println(g, K, a)");
    assert!(t.contains("func part(a int) {"), "{t}");
}

#[test]
fn go_local_shadowing_a_package_var_is_a_param() {
    let src = "package p\n\nvar g int = 1\n\nfunc use(int) {}\n\nfunc f() {\n\tvar g int = 2\n\tuse(g)\n}\n";
    let t = extract("t.go", src, "use(g)");
    assert!(t.contains("func part(g int) {"), "{t}");
}

#[test]
fn ts_module_items_and_imports_are_not_params() {
    let src = "import { join } from 'path';\nconst K = 2;\nlet g = 1;\nfunction h(n: number): number { return n; }\nclass C {}\n\nfunction f(a: number) {\n  const b: number = a;\n  return join(String(h(K + g + b)), String(new C()));\n}\n";
    let t = extract("t.ts", src, "join(String(h(K + g + b)), String(new C()))");
    assert!(t.contains("function part(b: number)"), "{t}");
}

#[test]
fn ts_local_shadowing_a_const_is_a_param() {
    let src = "const K = 2;\nfunction h(n: number) {}\nfunction f() {\n  const K: number = 5;\n  h(K);\n}\n";
    let t = extract("t.ts", src, "h(K)");
    assert!(t.contains("function part(K: number)"), "{t}");
}

#[test]
fn js_module_items_and_imports_are_not_params() {
    let src = "import fs from 'fs';\nconst K = 2;\nlet g = 1;\nfunction h(n) { return n; }\nclass C {}\n\nfunction f(a) {\n  const b = a;\n  return fs.read(h(K + g + b), new C());\n}\n";
    let t = extract("t.js", src, "fs.read(h(K + g + b), new C())");
    assert!(t.contains("function part(b)"), "{t}");
}

#[test]
fn js_local_shadowing_a_const_is_a_param() {
    let src = "const K = 2;\nfunction h(n) {}\nfunction f() {\n  const K = 5;\n  h(K);\n}\n";
    let t = extract("t.js", src, "h(K)");
    assert!(t.contains("function part(K)"), "{t}");
}

#[test]
fn py_import_used_in_an_if_guard_is_not_a_param() {
    let src = "from .globals import request\n\nclass A:\n    def f(self):\n        if request is not None:\n            request.host\n            x = 1\n";
    let t = extract("t.py", src, "request.host");
    assert!(t.contains("def part():"), "{t}");
}

// `global x` covers only the function that declares it: here x is local to inner
#[test]
fn py_outer_global_does_not_cover_an_inner_local() {
    let src = "x = 0\n\ndef outer():\n    global x\n    def inner(a):\n        x = a\n        print(x)\n    inner(1)\n";
    let t = extract("t.py", src, "print(x)");
    assert!(t.contains("def part(x):"), "{t}");
}
