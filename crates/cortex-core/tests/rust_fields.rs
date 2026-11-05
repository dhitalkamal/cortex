// rust struct fields as definitions, and the field uses that resolve to them:
// reads through self or a typed receiver, struct literals, and patterns.
// cortex-bench: field access was the largest goto-definition and find-usages
// gap (self.field, var.field, field usages).
use cortex_core::{Engine, Intent, Symbol, SymbolKind};

// field `x` and method `x` on one type: the classic same-name pair
const POINT: &str = "pub struct Point {\n\
\x20   pub x: i32,\n\
\x20   pub y: i32,\n\
}\n\
impl Point {\n\
\x20   pub fn x(&self) -> i32 { self.x }\n\
\x20   pub fn len(&self) -> i32 { self.x + self.y }\n\
}\n";

const USE: &str = "use crate::point::Point;\n\
fn make(x: i32) -> Point { Point { x, y: 0 } }\n\
fn read(p: &Point) -> i32 { let Point { x, .. } = p; p.y + x }\n\
fn infer() -> i32 { let q = make(1); q.y }\n\
fn untyped() { let f = |r| r.y; }\n\
fn calls(p: &Point) -> i32 { p.x() }\n";

fn load() -> Engine {
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/point.rs".into(), POINT.into()),
        ("src/use_it.rs".into(), USE.into()),
    ]);
    e
}

fn def(e: &Engine, name: &str, kind: SymbolKind) -> Symbol {
    e.graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name && d.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} {name}"))
}

/// the line text of every usage of a def, for readable asserts
fn usage_lines(e: &Engine, d: &Symbol) -> Vec<String> {
    e.graph()
        .usages(d)
        .iter()
        .map(|u| {
            let (_, _, line) = e.line_of(u.file, u.start_byte).unwrap();
            line.trim().to_string()
        })
        .collect()
}

/// goto-definition at the n-th occurrence of `needle` in a file, offset into it
fn goto(e: &Engine, path: &str, src: &str, needle: &str, nth: usize, off: usize) -> Vec<Symbol> {
    let at = src.match_indices(needle).nth(nth).unwrap().0 + off;
    let f = e.id_of(path).unwrap();
    e.resolve_method_call(f, at)
}

#[test]
fn fields_are_definitions_contained_by_their_struct() {
    let e = load();
    let x = def(&e, "x", SymbolKind::Field);
    assert_eq!(x.container.as_deref(), Some("Point"));
    let y = def(&e, "y", SymbolKind::Field);
    assert_eq!(y.container.as_deref(), Some("Point"));
}

#[test]
fn self_field_read_goes_to_the_field_not_the_same_named_method() {
    let e = load();
    // `{ self.x }` inside `fn x`
    let t = goto(&e, "src/point.rs", POINT, "self.x", 0, 5);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(
        (t[0].kind, t[0].container.as_deref()),
        (SymbolKind::Field, Some("Point"))
    );
}

#[test]
fn method_call_goes_to_the_method_not_the_same_named_field() {
    let e = load();
    let t = goto(&e, "src/use_it.rs", USE, "p.x()", 0, 2);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].kind, SymbolKind::Method);
}

#[test]
fn typed_and_inferred_receivers_reach_the_field() {
    let e = load();
    let t = goto(&e, "src/use_it.rs", USE, "p.y", 0, 2);
    assert_eq!(
        t.first().map(|s| s.kind),
        Some(SymbolKind::Field),
        "typed param"
    );
    let t = goto(&e, "src/use_it.rs", USE, "q.y", 0, 2);
    assert_eq!(
        t.first().map(|s| s.kind),
        Some(SymbolKind::Field),
        "inferred local"
    );
}

#[test]
fn field_usages_cover_reads_literals_and_patterns() {
    let e = load();
    let x = usage_lines(&e, &def(&e, "x", SymbolKind::Field));
    assert!(
        x.iter().any(|l| l.contains("{ self.x }")),
        "self read: {x:?}"
    );
    assert!(x.iter().any(|l| l.contains("self.x + self.y")), "{x:?}");
    assert!(
        x.iter().any(|l| l.contains("Point { x, y: 0 }")),
        "shorthand literal: {x:?}"
    );
    assert!(
        x.iter().any(|l| l.contains("let Point { x, .. }")),
        "pattern: {x:?}"
    );
    // the same-named method call is not a field use
    assert!(!x.iter().any(|l| l.contains("p.x()")), "{x:?}");

    let y = usage_lines(&e, &def(&e, "y", SymbolKind::Field));
    assert!(y.iter().any(|l| l.contains("y: 0")), "literal field: {y:?}");
    assert!(
        y.iter().any(|l| l.contains("p.y + x")),
        "typed param read: {y:?}"
    );
    // a receiver with no known type is omitted, not guessed
    assert!(!y.iter().any(|l| l.contains("|r| r.y")), "{y:?}");
}

#[test]
fn method_usages_do_not_include_field_reads() {
    let e = load();
    let m = usage_lines(&e, &def(&e, "x", SymbolKind::Method));
    assert!(m.iter().any(|l| l.contains("p.x()")), "{m:?}");
    assert!(!m.iter().any(|l| l.contains("self.x")), "{m:?}");
}

#[test]
fn a_field_and_a_method_sharing_a_name_are_not_diagnosed() {
    let e = load();
    let d: Vec<String> = e
        .diagnostics()
        .into_iter()
        .filter(|d| d.message.contains("`x`") || d.message.contains("`y`"))
        .map(|d| d.message)
        .collect();
    assert!(
        !d.iter()
            .any(|m| m.contains("duplicate") || m.contains("unused")),
        "{d:?}"
    );
}

#[test]
fn renaming_a_field_rewrites_uses_and_expands_shorthand() {
    let mut e = load();
    let point = e.id_of("src/point.rs").unwrap();
    let byte = POINT.find("pub x").unwrap() + 4;
    e.apply(Intent::Rename {
        file: point,
        byte,
        to: "col".into(),
    });
    let p = e.text(point);
    assert!(p.contains("pub col: i32"), "{p}");
    assert!(
        p.contains("{ self.col }") && p.contains("self.col + self.y"),
        "{p}"
    );
    assert!(p.contains("pub fn x(&self)"), "method untouched: {p}");
    let u = e.text(e.id_of("src/use_it.rs").unwrap());
    // shorthand keeps the local: `Point { x }` becomes `Point { col: x }`
    assert!(u.contains("Point { col: x, y: 0 }"), "{u}");
    assert!(u.contains("let Point { col: x, .. }"), "{u}");
    assert!(u.contains("p.x()"), "method call untouched: {u}");
}

// ripgrep has eight private `struct Config`s. A field use must reach the
// Config its own file sees (defined there, or imported), not every Config
// that happens to have a field of that name.
#[test]
fn same_named_structs_in_other_modules_do_not_share_field_uses() {
    let a = "struct Config { name: String }\n\
impl Config { fn show(&self) -> &str { &self.name } }\n";
    let b = "pub struct Config { pub name: String }\n\
impl Config { fn show(&self) -> &str { &self.name } }\n";
    let c = "use crate::b::Config;\n\
fn read(c: &Config) -> &str { &c.name }\n";
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/a.rs".into(), a.into()),
        ("src/b.rs".into(), b.into()),
        ("src/c.rs".into(), c.into()),
    ]);
    let a_id = e.id_of("src/a.rs").unwrap();
    let field_in = |file| {
        e.graph()
            .definitions()
            .into_iter()
            .find(|d| d.kind == SymbolKind::Field && d.file == file)
            .unwrap()
    };
    let files_of = |d: &Symbol| {
        let mut f: Vec<u32> = e.graph().usages(d).iter().map(|u| u.file).collect();
        f.sort();
        f.dedup();
        f
    };
    let b_id = e.id_of("src/b.rs").unwrap();
    let c_id = e.id_of("src/c.rs").unwrap();
    // a's private Config: only a's own read
    assert_eq!(files_of(&field_in(a_id)), vec![a_id]);
    // b's Config: its own read and c's, which imports it
    assert_eq!(files_of(&field_in(b_id)), vec![b_id, c_id]);
}

// a bare name never resolves to a field: axum's MethodRouter has fields named
// after http methods, and `use ...::post` must reach the function, not the
// field; ripgrep's `hyperlink::Interpolator` is a module path, not a field use
#[test]
fn bare_names_never_resolve_to_fields() {
    let src = "pub fn post() {}\n\
pub mod hyperlink { pub struct Interpolator; }\n\
pub struct Router { post: u8, hyperlink: u8 }\n\
fn f() { post(); let _ = hyperlink::Interpolator; }\n";
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", src);
    let at = src.find("post();").unwrap();
    let t = e.resolve_method_call(file, at);
    assert!(t.is_empty(), "a call is not a method call here: {t:?}");
    for name in ["post", "hyperlink"] {
        let field = def(&e, name, SymbolKind::Field);
        let lines = usage_lines(&e, &field);
        assert!(lines.is_empty(), "{name}: {lines:?}");
    }
    // and the function still gets its call
    let func = def(&e, "post", SymbolKind::Function);
    assert!(usage_lines(&e, &func).iter().any(|l| l.contains("post();")));
}

// axum's ErrorKind: struct-like variants repeat field names. Each variant's
// fields belong to that variant, so they are not duplicates, and a pattern
// naming the variant reaches them.
#[test]
fn enum_variant_fields_belong_to_their_variant() {
    let src = "pub enum ErrorKind {\n\
\x20   Wrong { key: String, value: String },\n\
\x20   Parse { value: String },\n\
}\n\
fn f(e: ErrorKind) {\n\
\x20   if let ErrorKind::Parse { value } = e {}\n\
}\n";
    let mut e = Engine::new();
    e.open("src/lib.rs", src);
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("duplicate")), "{d:?}");
    let parse_value = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.kind == SymbolKind::Field && d.container.as_deref() == Some("Parse"))
        .expect("Parse { value } field");
    let lines = usage_lines(&e, &parse_value);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("ErrorKind::Parse { value }")),
        "{lines:?}"
    );
}

// a struct declared inside a function (tests do this a lot) is a scoped
// item; its fields are still never reported unused
#[test]
fn fields_of_a_local_struct_are_not_reported_unused() {
    let src = "fn t() {\n\
\x20   struct Local { a: u8, b: u8 }\n\
\x20   let _ = Local { a: 1, b: 2 };\n\
}\n\
fn u() {\n\
\x20   struct Quiet { c: u8 }\n\
}\n";
    let mut e = Engine::new();
    e.open("src/lib.rs", src);
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("unused field")), "{d:?}");
}

// axum: a struct and an enum variant share a name in one file, each with a
// `key` field; two enums each have a variant WrongNumberOfParameters { got }
#[test]
fn repeated_container_names_in_one_file_are_not_duplicates() {
    let src = "pub struct InvalidUtf8 { key: u8 }\n\
pub enum A { InvalidUtf8 { key: u8 }, Wrong { got: u8 } }\n\
pub enum B { Wrong { got: u8 } }\n";
    let mut e = Engine::new();
    e.open("src/lib.rs", src);
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("duplicate")), "{d:?}");
}
