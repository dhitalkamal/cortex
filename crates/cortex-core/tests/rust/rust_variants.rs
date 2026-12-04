// rust enum variants as definitions contained by their enum, reached through
// qualified paths only (`Enum::V`, `m::Enum::V`, `Self::V`). A bare name never
// resolves to a variant: rust needs an import for that, and a project enum
// with an `Ok` variant must not capture prelude `Ok(..)`.
use cortex_core::{Engine, Intent, Symbol, SymbolKind};

const MODE: &str = "pub enum Mode {\n\
\x20   OneByOne,\n\
\x20   Batch(usize),\n\
\x20   Timed { secs: u64 },\n\
}\n\
impl Mode {\n\
\x20   pub fn single() -> Self { Self::OneByOne }\n\
}\n\
pub enum Status { Ok, Failed }\n";

const USE: &str = "use crate::mode::{Mode, Status};\n\
fn pick(n: usize) -> Mode {\n\
\x20   if n == 0 { return Mode::OneByOne; }\n\
\x20   if n > 9 { return Mode::Timed { secs: 1 }; }\n\
\x20   crate::mode::Mode::Batch(n)\n\
}\n\
fn size(m: &Mode) -> usize {\n\
\x20   match m {\n\
\x20       Mode::Batch(n) => *n,\n\
\x20       Mode::Timed { secs } => *secs as usize,\n\
\x20       Mode::OneByOne => 1,\n\
\x20   }\n\
}\n\
fn status() -> Result<Status, ()> { Ok(Status::Failed) }\n";

fn load() -> Engine {
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/mode.rs".into(), MODE.into()),
        ("src/pick.rs".into(), USE.into()),
    ]);
    e
}

fn variant(e: &Engine, name: &str) -> Symbol {
    e.graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name && d.kind == SymbolKind::Variant)
        .unwrap_or_else(|| panic!("no variant {name}"))
}

/// what the reference at the n-th `needle` in a file resolves to
fn resolve_at(
    e: &Engine,
    path: &str,
    src: &str,
    needle: &str,
    nth: usize,
    off: usize,
) -> Vec<Symbol> {
    let f = e.id_of(path).unwrap();
    let at = src.match_indices(needle).nth(nth).unwrap().0 + off;
    let r = e
        .graph()
        .symbol_at(f, at)
        .unwrap_or_else(|| panic!("no symbol at {needle}"))
        .clone();
    e.graph().resolve(&r)
}

fn lines(e: &Engine, d: &Symbol) -> Vec<String> {
    e.graph()
        .usages(d)
        .iter()
        .map(|u| {
            e.line_of(u.file, u.start_byte)
                .unwrap()
                .2
                .trim()
                .to_string()
        })
        .collect()
}

#[test]
fn variants_are_definitions_contained_by_their_enum() {
    let e = load();
    for v in ["OneByOne", "Batch", "Timed"] {
        assert_eq!(variant(&e, v).container.as_deref(), Some("Mode"), "{v}");
    }
    assert_eq!(variant(&e, "Ok").container.as_deref(), Some("Status"));
}

#[test]
fn qualified_paths_resolve_to_the_variant() {
    let e = load();
    let cases = [
        ("return Mode::OneByOne", 0, 13),
        ("Mode::Batch(n) =>", 0, 6),
        ("Mode::OneByOne => 1", 0, 6),
        ("crate::mode::Mode::Batch(n)", 0, 19),
    ];
    for (needle, nth, off) in cases {
        let t = resolve_at(&e, "src/pick.rs", USE, needle, nth, off);
        assert_eq!(t.len(), 1, "{needle}: {t:?}");
        assert_eq!(t[0].kind, SymbolKind::Variant, "{needle}");
    }
}

#[test]
fn struct_like_variant_literals_and_patterns_resolve() {
    let e = load();
    for needle in ["Mode::Timed { secs: 1 }", "Mode::Timed { secs } =>"] {
        let t = resolve_at(&e, "src/pick.rs", USE, needle, 0, 6);
        assert_eq!(
            t.first().map(|s| s.kind),
            Some(SymbolKind::Variant),
            "{needle}: {t:?}"
        );
    }
}

#[test]
fn self_qualified_variant_resolves_inside_the_impl() {
    let e = load();
    let t = resolve_at(&e, "src/mode.rs", MODE, "Self::OneByOne", 0, 6);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].container.as_deref(), Some("Mode"));
}

#[test]
fn a_bare_ok_is_never_a_project_variant() {
    let e = load();
    let f = e.id_of("src/pick.rs").unwrap();
    let at = USE.find("Ok(Status").unwrap();
    if let Some(r) = e.graph().symbol_at(f, at).cloned() {
        let t = e.graph().resolve(&r);
        assert!(t.iter().all(|d| d.kind != SymbolKind::Variant), "{t:?}");
    }
    // and the variant has no usage there
    let ok = lines(&e, &variant(&e, "Ok"));
    assert!(ok.is_empty(), "{ok:?}");
}

#[test]
fn variant_usages_list_the_qualified_uses() {
    let e = load();
    let one = lines(&e, &variant(&e, "OneByOne"));
    assert!(
        one.iter().any(|l| l.contains("return Mode::OneByOne")),
        "{one:?}"
    );
    assert!(
        one.iter().any(|l| l.contains("Mode::OneByOne => 1")),
        "{one:?}"
    );
    assert!(one.iter().any(|l| l.contains("Self::OneByOne")), "{one:?}");
    let failed = lines(&e, &variant(&e, "Failed"));
    assert!(
        failed.iter().any(|l| l.contains("Status::Failed")),
        "{failed:?}"
    );
}

#[test]
fn same_named_variants_of_two_enums_stay_apart() {
    let src = "pub enum A { X, Y }\npub enum B { X }\nfn f() { let _ = A::X; let _ = B::X; }\n";
    let mut e = Engine::new();
    e.open("src/lib.rs", src);
    let a_x = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| {
            d.kind == SymbolKind::Variant && d.name == "X" && d.container.as_deref() == Some("A")
        })
        .unwrap();
    let uses = lines(&e, &a_x);
    assert_eq!(uses.len(), 1, "{uses:?}");
}

#[test]
fn variants_bring_no_new_diagnostics() {
    let e = load();
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(
        !d.iter()
            .any(|m| ["OneByOne", "Batch", "Timed", "Ok", "Failed"]
                .iter()
                .any(|v| m.contains(&format!("`{v}`")))),
        "{d:?}"
    );
    // an enum inside a function: its variants are not reported unused either
    let mut e = Engine::new();
    e.open(
        "src/lib.rs",
        "fn t() { enum Local { A, B } let _ = Local::A; }\n",
    );
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("variant")), "{d:?}");
}

#[test]
fn renaming_a_variant_rewrites_its_qualified_uses() {
    let mut e = load();
    let mode = e.id_of("src/mode.rs").unwrap();
    e.apply(Intent::Rename {
        file: mode,
        byte: MODE.find("OneByOne").unwrap(),
        to: "Single".into(),
    });
    let m = e.text(mode);
    assert!(
        m.contains("    Single,") && m.contains("Self::Single"),
        "{m}"
    );
    let u = e.text(e.id_of("src/pick.rs").unwrap());
    assert!(
        u.contains("return Mode::Single;") && u.contains("Mode::Single => 1"),
        "{u}"
    );
}

// the dangerous case: the enum with an `Ok` variant and a prelude `Ok(..)` in
// the same file, where same-file bare names resolve without any import
#[test]
fn a_same_file_bare_ok_is_never_the_local_variant() {
    let src = "pub enum Status { Ok, Failed }\n\
fn f() -> Result<u8, ()> { let _ = Status::Ok; Ok(1) }\n";
    let mut e = Engine::new();
    let f = e.open("src/lib.rs", src);
    let at = src.find("Ok(1)").unwrap();
    if let Some(r) = e.graph().symbol_at(f, at).cloned() {
        let t = e.graph().resolve(&r);
        assert!(t.iter().all(|d| d.kind != SymbolKind::Variant), "{t:?}");
    }
    let ok = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.kind == SymbolKind::Variant && d.name == "Ok")
        .unwrap();
    let uses = lines(&e, &ok);
    assert_eq!(uses.len(), 1, "only Status::Ok: {uses:?}");
}
