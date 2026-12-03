// call hierarchy across the supported languages: methods and bound
// functions are enclosing defs, nested defs keep their own calls, member
// calls count as callers, and `line` picks which same-named def is meant.
use cortex_core::{Engine, Symbol};

fn names(v: Vec<Symbol>) -> Vec<String> {
    let mut out: Vec<String> = v.into_iter().map(|s| s.name).collect();
    out.sort();
    out
}

fn open(path: &str, src: &str) -> (Engine, u32) {
    let mut engine = Engine::new();
    let f = engine.open(path, src);
    (engine, f)
}

#[test]
fn go_method_is_an_enclosing_def() {
    let src = "package main\n\nfunc tickCmd() {}\n\nfunc (m model) Init() {\n\ttickCmd()\n}\n\ntype model struct{}\n";
    let (e, f) = open("m.go", src);
    assert_eq!(names(e.callers(f, "tickCmd")), vec!["Init"]);
    assert_eq!(names(e.callees(f, "Init")), vec!["tickCmd"]);
}

#[test]
fn ts_const_arrow_is_an_enclosing_def() {
    let src = "function tick() {}\nconst f = () => {\n  tick();\n};\n";
    let (e, f) = open("a.ts", src);
    assert_eq!(names(e.callers(f, "tick")), vec!["f"]);
    assert_eq!(names(e.callees(f, "f")), vec!["tick"]);
}

#[test]
fn nested_const_arrow_keeps_its_own_callees() {
    let src = "function a() {}\nfunction b() {}\nfunction Comp() {\n  const close = () => {\n    a();\n  };\n  b();\n}\n";
    let (e, f) = open("c.tsx", src);
    assert_eq!(names(e.callees(f, "close")), vec!["a"]);
    assert_eq!(names(e.callees(f, "Comp")), vec!["b"]);
    assert_eq!(names(e.callers(f, "a")), vec!["close"]);
}

#[test]
fn js_function_expression_binding() {
    let src = "function t() {}\nconst g = function () {\n  t();\n};\n";
    let (e, f) = open("g.js", src);
    assert_eq!(names(e.callers(f, "t")), vec!["g"]);
}

#[test]
fn private_and_string_named_methods() {
    let src =
        "function t() {}\nclass K {\n  #p() {\n    t();\n  }\n  'str-name'() {\n    t();\n  }\n}\n";
    let (e, f) = open("k.ts", src);
    assert_eq!(names(e.callers(f, "t")), vec!["#p", "str-name"]);
}

#[test]
fn callees_exclude_nested_defs_python() {
    let src = "def helper():\n    pass\n\ndef other():\n    pass\n\ndef outer():\n    other()\n    def inner():\n        helper()\n    return inner\n";
    let (e, f) = open("p.py", src);
    // `inner` is named (not called) in outer; its body's helper() is not outer's
    assert_eq!(names(e.callees(f, "outer")), vec!["inner", "other"]);
    assert_eq!(names(e.callees(f, "inner")), vec!["helper"]);
}

#[test]
fn python_callers_include_self_calls() {
    let src =
        "class A:\n    def pre(self):\n        pass\n\n    def full(self):\n        self.pre()\n";
    let (e, f) = open("a.py", src);
    assert_eq!(names(e.callers(f, "pre")), vec!["full"]);
}

#[test]
fn ts_callers_include_this_calls() {
    let src = "class A {\n  pre() {}\n  full() {\n    this.pre();\n  }\n}\n";
    let (e, f) = open("a.ts", src);
    assert_eq!(names(e.callers(f, "pre")), vec!["full"]);
}

#[test]
fn rust_callers_include_self_calls() {
    let src = "struct A;\nimpl A {\n    fn pre(&self) {}\n    fn full(&self) { self.pre(); }\n}\n";
    let (e, f) = open("a.rs", src);
    assert_eq!(names(e.callers(f, "pre")), vec!["full"]);
}

#[test]
fn callable_def_wins_over_a_field_without_a_line() {
    let src = "struct Db { dirs: Vec<u8> }\nfn helper() {}\nimpl Db {\n    fn dirs(&self) { helper(); }\n}\n";
    let (e, f) = open("db.rs", src);
    assert_eq!(names(e.callees(f, "dirs")), vec!["helper"]);
}

#[test]
fn line_picks_among_same_named_defs() {
    let src = "fn one() {}\nfn two() {}\nstruct S;\nimpl S {\n    fn run(&self) { one(); }\n}\nstruct T;\nimpl T {\n    fn run(&self) { two(); }\n}\n";
    let (e, f) = open("r.rs", src);
    assert_eq!(names(e.callees_at(f, "run", Some(5))), vec!["one"]);
    assert_eq!(names(e.callees_at(f, "run", Some(9))), vec!["two"]);
    assert!(e.callees_at(f, "run", Some(1)).is_empty());
}
