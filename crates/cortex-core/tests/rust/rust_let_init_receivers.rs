//! a rust receiver bound by `let x = <init>` is exact when the initializer's
//! type is a project type the engine can know (assoc fn returning Self or T,
//! struct literal, unwrap/expect/? on Result or Option, references, rebinds,
//! free fns returning T). everything else stays a possible (maybe) use of
//! every method of that name. two types share `go` so exact vs possible shows.
use cortex_core::{Engine, Symbol};

const TYPES: &str = "\
struct Alpha { n: u8 }
struct Beta { n: u8 }
impl Alpha {
    fn new() -> Self { Alpha { n: 0 } }
    fn from_parts(n: u8) -> Alpha { Alpha { n } }
    fn open() -> Result<Self, String> { Ok(Alpha { n: 0 }) }
    fn find() -> Option<Alpha> { None }
    fn make_u8() -> u8 { 0 }
    fn go(&self) {}
}
impl Beta {
    fn new() -> Beta { Beta { n: 0 } }
    fn open() -> Result<Beta, String> { Ok(Beta { n: 0 }) }
    fn go(&self) {}
    fn nothere(&self) {}
}
fn make_alpha() -> Alpha { Alpha::new() }
";

// (exact labels, possible labels) of the member use under test
type Probe = (Vec<String>, Vec<String>);

fn label(d: &Symbol) -> String {
    format!("{:?}:{}", d.kind, d.container.clone().unwrap_or_default())
}

fn open(body: &str) -> (Engine, String) {
    let src = format!("{TYPES}{body}");
    let mut e = Engine::new();
    e.open("src/lib.rs", &src);
    (e, src)
}

// a use is "recv.name" or "recv.name#n" for the nth (0-based) occurrence;
// returns the byte offset of the member name
fn at(src: &str, spec: &str) -> usize {
    let (text, nth) = match spec.split_once('#') {
        Some((t, n)) => (t, n.parse::<usize>().unwrap()),
        None => (spec, 0),
    };
    let start = src
        .match_indices(text)
        .nth(nth)
        .unwrap_or_else(|| panic!("no {spec:?} in source"))
        .0;
    start + text.find('.').unwrap() + 1
}

fn name_of(spec: &str) -> &str {
    let text = spec.split('#').next().unwrap();
    &text[text.find('.').unwrap() + 1..]
}

fn probe_at(e: &Engine, name: &str, pos: usize) -> Probe {
    let pick = |possible: bool| {
        let mut out: Vec<String> = e
            .graph()
            .definitions()
            .iter()
            .filter(|d| d.name == name)
            .filter(|d| {
                let uses = if possible {
                    e.graph().possible_usages(d)
                } else {
                    e.graph().usages(d)
                };
                uses.iter().any(|u| u.start_byte == pos && u.name == name)
            })
            .map(label)
            .collect();
        out.sort();
        out
    };
    (pick(false), pick(true))
}

fn probes(body: &str, uses: &[&str]) -> Vec<Probe> {
    let (e, src) = open(body);
    uses.iter()
        .map(|u| probe_at(&e, name_of(u), at(&src, u)))
        .collect()
}

fn alpha() -> Probe {
    (vec!["Method:Alpha".into()], vec![])
}

fn beta() -> Probe {
    (vec!["Method:Beta".into()], vec![])
}

fn maybe_both() -> Probe {
    (vec![], vec!["Method:Alpha".into(), "Method:Beta".into()])
}

#[test]
fn assoc_new_receiver_is_exact() {
    let body = "fn f() {\n    let a = Alpha::new();\n    a.go();\n    let b = Beta::new();\n    b.go();\n}\n";
    assert_eq!(probes(body, &["a.go", "b.go"]), vec![alpha(), beta()]);
}

#[test]
fn from_assoc_fn_returning_t_is_exact() {
    let body = "fn f() {\n    let x = Alpha::from_parts(1);\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![alpha()]);
}

#[test]
fn struct_literal_receiver_is_exact() {
    let body = "fn f() {\n    let x = Alpha { n: 1 };\n    x.go();\n    let y = Beta { n: 2 };\n    y.go();\n}\n";
    assert_eq!(probes(body, &["x.go", "y.go"]), vec![alpha(), beta()]);
}

#[test]
fn unwrap_and_expect_on_result_are_exact() {
    let body = "fn f() {\n    let x = Alpha::open().unwrap();\n    x.go();\n    let y = Beta::open().expect(\"beta\");\n    y.go();\n}\n";
    assert_eq!(probes(body, &["x.go", "y.go"]), vec![alpha(), beta()]);
}

#[test]
fn question_mark_on_result_is_exact() {
    let body =
        "fn f() -> Result<(), String> {\n    let x = Beta::open()?;\n    x.go();\n    Ok(())\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![beta()]);
}

#[test]
fn option_unwrap_is_exact() {
    let body = "fn f() {\n    let x = Alpha::find().unwrap();\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![alpha()]);
}

#[test]
fn reference_initializer_is_exact() {
    let body = "fn f() {\n    let a = &Alpha::new();\n    a.go();\n    let b = &mut Beta::new();\n    b.go();\n    let c = (Alpha::new());\n    c.go();\n    let d = &(Beta::new());\n    d.go();\n}\n";
    let got = probes(body, &["a.go", "b.go", "c.go", "d.go"]);
    assert_eq!(got, vec![alpha(), beta(), alpha(), beta()]);
}

#[test]
fn rebind_let_is_exact() {
    let body = "fn f() {\n    let a = Alpha::new();\n    let b = a;\n    b.go();\n    let c = b;\n    c.go();\n}\n";
    assert_eq!(probes(body, &["b.go", "c.go"]), vec![alpha(), alpha()]);
}

#[test]
fn free_fn_returning_type_is_exact() {
    let body = "fn f() {\n    let x = make_alpha();\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![alpha()]);
}

#[test]
fn shadowing_by_later_let_uses_inner_type() {
    let body = "fn f() {\n    let x = Alpha::new();\n    let x = Beta::new();\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![beta()]);
}

#[test]
fn shadowing_by_param_or_pattern_stays_possible() {
    let bodies = [
        ("closure", "fn f() {\n    let x = Alpha::new();\n    let c = |x| x.go();\n}\n"),
        ("for", "fn f(v: Vec<u8>) {\n    let x = Alpha::new();\n    for x in v {\n        x.go();\n    }\n}\n"),
        ("match", "fn f(v: Option<u8>) {\n    let x = Alpha::new();\n    match v {\n        Some(x) => x.go(),\n        None => {}\n    }\n}\n"),
        ("if let", "fn f(v: Option<u8>) {\n    let x = Alpha::new();\n    if let Some(x) = v {\n        x.go();\n    }\n}\n"),
        ("tuple", "fn f(v: (u8, u8)) {\n    let x = Alpha::new();\n    let (x, _y) = v;\n    x.go();\n}\n"),
    ];
    let got: Vec<(&str, Probe)> = bodies
        .iter()
        .map(|(n, body)| (*n, probes(body, &["x.go"]).remove(0)))
        .collect();
    let want: Vec<(&str, Probe)> = bodies.iter().map(|(n, _)| (*n, maybe_both())).collect();
    assert_eq!(got, want);
}

#[test]
fn inner_block_shadow_does_not_leak() {
    let body = "fn f() {\n    let x = Alpha::new();\n    {\n        let x = Beta::new();\n        x.go();\n    }\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go#0", "x.go#1"]), vec![beta(), alpha()]);
}

#[test]
fn non_project_type_stays_possible() {
    let body = "fn f() {\n    let v = Vec::new();\n    v.go();\n    let s = String::from(\"x\");\n    s.go();\n}\n";
    assert_eq!(
        probes(body, &["v.go", "s.go"]),
        vec![maybe_both(), maybe_both()]
    );
}

#[test]
fn missing_method_gives_nothing_exact() {
    // Alpha has no `nothere`; only Beta defines it
    let body = "fn f() {\n    let x = Alpha::new();\n    x.nothere();\n}\n";
    let got = probes(body, &["x.nothere"]);
    assert_eq!(
        got.into_iter().map(|p| p.0).collect::<Vec<_>>(),
        vec![Vec::<String>::new()]
    );
}

#[test]
fn result_without_unwrap_stays_possible() {
    let body = "fn f() {\n    let x = Alpha::open();\n    x.go();\n    let y = Alpha::find();\n    y.go();\n}\n";
    assert_eq!(
        probes(body, &["x.go", "y.go"]),
        vec![maybe_both(), maybe_both()]
    );
}

#[test]
fn assoc_fn_returning_other_type_stays_possible() {
    let body = "fn f() {\n    let x = Alpha::make_u8();\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![maybe_both()]);
}

#[test]
fn two_impls_disagreeing_returns_stays_possible() {
    let body = "trait Mk { fn make() -> u8; }\nimpl Alpha { fn make() -> Self { Alpha { n: 0 } } }\nimpl Mk for Alpha { fn make() -> u8 { 0 } }\nfn f() {\n    let x = Alpha::make();\n    x.go();\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![maybe_both()]);
}

#[test]
fn macro_receiver_is_exact() {
    let body = "fn f() {\n    let x = Beta::new();\n    println!(\"{}\", x.go());\n}\n";
    assert_eq!(probes(body, &["x.go"]), vec![beta()]);
}

#[test]
fn goto_agrees_with_find_usages() {
    let body = "fn f() {\n    let a = Alpha::new();\n    let b = a;\n    b.go();\n}\n";
    let (e, src) = open(body);
    let pos = at(&src, "b.go");
    let (exact, _) = probe_at(&e, "go", pos);
    let file = e.id_of("src/lib.rs").unwrap();
    let mut went: Vec<String> = e.resolve_method_call(file, pos).iter().map(label).collect();
    went.sort();
    assert_eq!(
        (exact, went),
        (
            vec!["Method:Alpha".to_string()],
            vec!["Method:Alpha".to_string()]
        )
    );
}
