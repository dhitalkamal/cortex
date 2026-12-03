// `use self::Mode::{Auto, Always}` / `use crate::m::Mode::Never;` import enum
// variants by name. A bare `Auto` then resolves to the variant, like after a
// glob (#46), instead of stopping at the import line.
use cortex_core::{Engine, Symbol, SymbolKind};

const MODE: &str = "pub enum Mode { Auto, Always, Never }\n";
const USE: &str = "use crate::mode::Mode::Never;\n\
fn pick(n: u8) -> crate::mode::Mode {\n\
\x20   use crate::mode::Mode::{Auto, Always};\n\
\x20   match n { 0 => Auto, 1 => Always, _ => Never }\n\
}\n";

fn engine() -> Engine {
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/mode.rs".into(), MODE.into()),
        ("src/pick.rs".into(), USE.into()),
    ]);
    e
}

fn resolves(e: &Engine, needle: &str) -> Vec<Symbol> {
    let f = e.id_of("src/pick.rs").unwrap();
    let at = USE.find(needle).unwrap();
    let r = e.graph().symbol_at(f, at).cloned().unwrap();
    e.graph().resolve(&r)
}

#[test]
fn a_variant_imported_by_name_resolves_to_the_variant() {
    let e = engine();
    for needle in ["Auto, 1", "Always, _", "Never }"] {
        let t = resolves(&e, needle);
        assert_eq!(t.len(), 1, "{needle}: {t:?}");
        assert_eq!(
            (t[0].kind, t[0].container.as_deref()),
            (SymbolKind::Variant, Some("Mode")),
            "{needle}"
        );
    }
}

#[test]
fn the_variant_lists_the_bare_use() {
    let e = engine();
    let never = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.kind == SymbolKind::Variant && d.name == "Never")
        .unwrap();
    let f = e.id_of("src/pick.rs").unwrap();
    let lines: Vec<usize> = e
        .graph()
        .usages(&never)
        .iter()
        .filter(|u| u.file == f)
        .map(|u| e.line_of(f, u.start_byte).unwrap().0 + 1)
        .collect();
    assert!(lines.contains(&4), "{lines:?}");
}

// the enum in the same file as the import: resolving to the variant must not
// make the import read as unused
#[test]
fn a_same_file_variant_import_still_counts_as_used() {
    let src = "pub enum When { Auto, Never }\n\
pub fn f() -> When {\n\
\x20   use self::When::Auto;\n\
\x20   Auto\n\
}\n";
    let mut e = Engine::new();
    e.open("src/lib.rs", src);
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("unused import")), "{d:?}");
}
