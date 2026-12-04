//! the let-initializer receiver answer (`let x = Alpha::new(); x.go();`) must
//! follow edits: changing an assoc fn's return type or the initializer in
//! place, reopening a path, or adding a disagreeing impl in another file all
//! change the answer with no stale cache.
use cortex_core::{Engine, FileId, Intent, Symbol};

const LIB: &str = "\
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
fn f() {
    let x = Alpha::new();
    x.go();
}
";

// (exact labels, possible labels) of the `x.go` use
type Probe = (Vec<String>, Vec<String>);

fn label(d: &Symbol) -> String {
    format!("{:?}:{}", d.kind, d.container.clone().unwrap_or_default())
}

fn probe(e: &Engine, src: &str) -> Probe {
    let pos = src.find("x.go").unwrap() + 2;
    let pick = |possible: bool| {
        let mut out: Vec<String> = e
            .graph()
            .definitions()
            .iter()
            .filter(|d| d.name == "go")
            .filter(|d| {
                let uses = if possible {
                    e.graph().possible_usages(d)
                } else {
                    e.graph().usages(d)
                };
                uses.iter().any(|u| u.start_byte == pos && u.name == "go")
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

fn beta() -> Probe {
    (vec!["Method:Beta".into()], vec![])
}

fn maybe_both() -> Probe {
    (vec![], vec!["Method:Alpha".into(), "Method:Beta".into()])
}

// replaces the first `from` in the file with `to` through the edit intent and
// mirrors it in the tracked text
fn edit(e: &mut Engine, file: FileId, src: &mut String, from: &str, to: &str) {
    let start = src.find(from).unwrap();
    let old_end = start + from.len();
    src.replace_range(start..old_end, to);
    e.apply(Intent::Edit {
        file,
        start,
        old_end,
        text: to.to_string(),
    });
}

#[test]
fn editing_the_return_type_of_an_assoc_fn_flips_the_answer() {
    let mut src = LIB.to_string();
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", &src);
    let first = probe(&e, &src);

    edit(
        &mut e,
        file,
        &mut src,
        "fn new() -> Self",
        "fn new() -> Beta",
    );
    let second = probe(&e, &src);

    edit(
        &mut e,
        file,
        &mut src,
        "fn new() -> Beta { Alpha",
        "fn new() -> Self { Alpha",
    );
    let third = probe(&e, &src);

    assert_eq!(
        vec![first, second, third],
        vec![alpha(), maybe_both(), alpha()]
    );
}

#[test]
fn editing_the_let_initializer_flips_the_answer() {
    let mut src = LIB.to_string();
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", &src);
    let first = probe(&e, &src);

    edit(
        &mut e,
        file,
        &mut src,
        "let x = Alpha::new()",
        "let x = Beta::new()",
    );
    let second = probe(&e, &src);

    assert_eq!(vec![first, second], vec![alpha(), beta()]);
}

#[test]
fn reopening_a_file_keeps_the_answer() {
    let mut e = Engine::new();
    let first_id = e.open("src/lib.rs", LIB);
    let before = probe(&e, LIB);
    let again_id = e.open("src/lib.rs", LIB);
    let after = probe(&e, LIB);
    assert_eq!(first_id, again_id);
    assert_eq!(vec![before, after], vec![alpha(), alpha()]);
}

#[test]
fn reopening_with_a_different_return_type_flips_the_answer() {
    let changed = LIB.replace("fn new() -> Self", "fn new() -> Beta");
    let mut e = Engine::new();
    e.open("src/lib.rs", LIB);
    let before = probe(&e, LIB);
    e.open("src/lib.rs", &changed);
    let after = probe(&e, &changed);
    assert_eq!(vec![before, after], vec![alpha(), maybe_both()]);
}

#[test]
fn adding_an_impl_with_disagreeing_return_in_another_file() {
    let lib = format!("mod other;\n{LIB}");
    let mut e = Engine::new();
    e.open("src/lib.rs", &lib);
    let before = probe(&e, &lib);

    e.open(
        "src/other.rs",
        "use crate::Alpha;\nimpl Alpha {\n    fn new() -> u8 { 0 }\n}\n",
    );
    let after = probe(&e, &lib);

    assert_eq!(vec![before, after], vec![alpha(), maybe_both()]);
}
