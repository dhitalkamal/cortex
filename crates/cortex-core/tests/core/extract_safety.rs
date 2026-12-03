// extract used to produce code that does not compile (warden cortex tour):
// the call was spliced in with no `;` and no line break, a variable declared
// in the selection but used after it was moved away, and a free variable of
// unknown type was silently left out of the parameters. Now extract refuses
// those selections with a reason, and splices statements cleanly.
use cortex_core::intent::Intent;
use cortex_core::Engine;

/// Asks `extract_blocker` on the original text, then applies the extract.
/// Returns the engine, the file and the blocker's answer.
fn extract(src: &str, from: &str, to: &str, name: &str) -> (Engine, u32, Option<String>) {
    let mut engine = Engine::new();
    let file = engine.open("src/lib.rs", src);
    let start = src.find(from).unwrap();
    let end = src.find(to).unwrap() + to.len();
    let why = engine.extract_blocker(file, start, end);
    engine.apply(Intent::Extract {
        file,
        start,
        end,
        name: name.into(),
    });
    (engine, file, why)
}

// warden's plan_organize: `ext` is declared in the selection and used after
const ORGANIZE: &str = "\
struct Entry { name: String }
fn category(e: &str) -> &str { e }
fn organize(entry: &Entry) -> String {
    let ext = entry.name.as_str();
    let cat = category(ext);
    cat.to_string()
}
";

#[test]
fn a_selection_declaring_a_local_used_after_it_is_refused() {
    let (engine, file, why) = extract(ORGANIZE, "let ext", "as_str();\n", "part");
    assert_eq!(engine.text(file), ORGANIZE);
    let why = why.unwrap();
    assert!(why.contains("`ext`"), "{why}");
}

#[test]
fn a_free_variable_of_unknown_type_is_refused() {
    let src = "fn f() {\n    let g = |e| {\n        e.go()\n    };\n}\n";
    let (engine, file, why) = extract(src, "e.go()", "e.go()", "part");
    assert_eq!(engine.text(file), src);
    let why = why.unwrap();
    assert!(why.contains("`e`"), "{why}");
}

#[test]
fn statements_are_spliced_with_a_semicolon_and_reindented() {
    let src = "\
fn log(_x: u32) {}
fn f(n: u32) {
    if n > 0 {
        log(n);
        log(n + 1);
    }
}
";
    // the selection runs through the line break and the next indent, as an
    // editor selection of whole lines does
    let (engine, file, why) = extract(src, "log(n);", "log(n + 1);\n    ", "part");
    assert_eq!(why, None);
    let text = engine.text(file);
    assert!(
        text.contains("    if n > 0 {\n        part(n);\n    }\n"),
        "{text}"
    );
    assert!(
        text.contains("fn part(n: u32) {\n    log(n);\n    log(n + 1);\n}"),
        "{text}"
    );
}

// the declared type is copied as written: a parameter typed `&Entry` stays a
// reference (navigation inference only keeps the head `Entry`)
#[test]
fn parameters_keep_their_declared_types() {
    let src = "struct Entry { size: u64 }\nfn show(_e: &Entry, _n: u32) {}\nfn f(entry: &Entry, n: u32) {\n    show(entry, n);\n}\n";
    let (engine, file, why) = extract(src, "show(entry, n)", "show(entry, n)", "total");
    assert_eq!(why, None);
    let text = engine.text(file);
    assert!(text.contains("total(entry, n)"), "{text}");
    assert!(text.contains("fn total(entry: &Entry, n: u32)"), "{text}");
}

// extract makes a free function, which has no `self`
#[test]
fn a_selection_using_self_is_refused() {
    let src =
        "struct S { n: u8 }\nimpl S {\n    fn f(&self) -> u8 {\n        self.n + 1\n    }\n}\n";
    let (engine, file, why) = extract(src, "self.n + 1", "self.n + 1", "part");
    assert_eq!(engine.text(file), src);
    let why = why.unwrap();
    assert!(why.contains("self"), "{why}");
}

// warden's plan_dedupe: `by_size` is filled in the selection and read after
// it, so passing it in by value would move it away (E0382)
#[test]
fn an_owned_local_used_after_the_selection_is_refused() {
    let src = "\
fn f(entries: &[u64]) -> usize {
    let mut by_size: Vec<u64> = Vec::new();
    for e in entries {
        by_size.push(*e);
    }
    by_size.len()
}
";
    let (engine, file, why) = extract(src, "for e in entries", "    }\n", "fill");
    assert_eq!(engine.text(file), src);
    assert!(why.unwrap().contains("`by_size`"));
}

// a reference or a primitive is Copy: using it after the selection is fine
#[test]
fn a_reference_or_primitive_used_after_the_selection_is_fine() {
    let src = "\
fn log(_x: u32) {}
fn f(n: u32, s: &str) -> usize {
    log(n);
    log(s.len() as u32);
    n as usize + s.len()
}
";
    let (_, _, why) = extract(src, "log(n);", "as u32);", "part");
    assert_eq!(why, None);
}
