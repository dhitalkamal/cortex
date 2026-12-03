//! soundness guards for let-initializer receivers: a shadow that only exists
//! inside macro token trees, and a bare fn name that is imported from outside
//! the project, must never produce a wrong exact edge. they stay possible.
use cortex_core::{Engine, Symbol};

const TYPES: &str = "\
struct Alpha { n: u8 }
struct Beta { n: u8 }
impl Alpha {
    fn new() -> Self { Alpha { n: 0 } }
    fn go(&self) {}
}
impl Beta {
    fn new() -> Beta { Beta { n: 0 } }
    fn go(&self) {}
}
";

// (exact labels, possible labels) of the member use under test
type Probe = (Vec<String>, Vec<String>);

fn label(d: &Symbol) -> String {
    format!("{:?}:{}", d.kind, d.container.clone().unwrap_or_default())
}

fn probes(body: &str, uses: &[&str]) -> Vec<Probe> {
    let src = format!("{TYPES}{body}");
    let mut e = Engine::new();
    e.open("src/lib.rs", &src);
    uses.iter().map(|u| probe(&e, &src, u)).collect()
}

// a use is "recv.name" or "recv.name#n" for the nth (0-based) occurrence
fn probe(e: &Engine, src: &str, spec: &str) -> Probe {
    let (text, nth) = match spec.split_once('#') {
        Some((t, n)) => (t, n.parse::<usize>().unwrap()),
        None => (spec, 0),
    };
    let dot = text.find('.').unwrap();
    let name = &text[dot + 1..];
    let pos = src
        .match_indices(text)
        .nth(nth)
        .unwrap_or_else(|| panic!("no {spec:?} in source"))
        .0
        + dot
        + 1;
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

fn alpha() -> Probe {
    (vec!["Method:Alpha".into()], vec![])
}

fn maybe_both() -> Probe {
    (vec![], vec!["Method:Alpha".into(), "Method:Beta".into()])
}

#[test]
fn shadow_inside_macro_tokens_stays_possible() {
    let body = "\
fn closure_in_macro(v: Vec<Beta>) {
    let a = Alpha::new();
    assert!(v.iter().all(|a| a.go()));
}
fn let_in_macro() {
    let a = Alpha::new();
    some_macro! { let a = Beta::new(); a.go(); }
}
fn no_shadow() {
    let a = Alpha::new();
    println!(\"{}\", a.go());
}
";
    assert_eq!(
        probes(body, &["a.go#0", "a.go#1", "a.go#2"]),
        vec![maybe_both(), maybe_both(), alpha()]
    );
}

#[test]
fn imported_free_fn_is_not_the_project_fn() {
    let imported = "\
mod util {
    pub fn make_alpha() -> super::Alpha { super::Alpha::new() }
}
use other_crate::make_alpha;
fn f() {
    let x = make_alpha();
    x.go();
}
";
    let own = "\
fn make_alpha() -> Alpha { Alpha::new() }
fn g() {
    let x = make_alpha();
    x.go();
}
";
    assert_eq!(
        (probes(imported, &["x.go"]), probes(own, &["x.go"])),
        (vec![maybe_both()], vec![alpha()])
    );
}
