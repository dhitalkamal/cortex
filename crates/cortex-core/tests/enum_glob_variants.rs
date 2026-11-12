// `use self::E::*` brings E's variants into scope by bare name (fd:
// `use self::StripCwdWhen::*` then `Auto`). The glob provides exactly E's
// variants: a project enum without `Ok` does not claim prelude `Ok(..)`
// (ripgrep's `use self::SummaryKind::*`), and a glob of an enum outside the
// project stays opaque.
use cortex_core::{Engine, Symbol, SymbolKind};

const SRC: &str = "pub enum When { Auto, Always, Never }\n\
pub enum Kind { Count, Quiet }\n\
fn pick(w: Option<When>) -> When {\n\
\x20   use self::When::*;\n\
\x20   match w { Some(x) => x, None => Auto }\n\
}\n\
fn never() -> When {\n\
\x20   use self::When::*;\n\
\x20   Never\n\
}\n\
fn kind() -> Result<u8, ()> {\n\
\x20   use self::Kind::*;\n\
\x20   let _ = Count;\n\
\x20   Ok(1)\n\
}\n\
fn ext() {\n\
\x20   use std::cmp::Ordering::*;\n\
\x20   let _ = Less;\n\
}\n";

fn engine() -> (Engine, u32) {
    let mut e = Engine::new();
    let f = e.open("src/lib.rs", SRC);
    (e, f)
}

fn variant(e: &Engine, name: &str) -> Symbol {
    e.graph()
        .definitions()
        .into_iter()
        .find(|d| d.kind == SymbolKind::Variant && d.name == name)
        .unwrap()
}

fn resolves_to(e: &Engine, f: u32, needle: &str) -> Vec<Symbol> {
    let at = SRC.find(needle).unwrap();
    let r = e.graph().symbol_at(f, at).cloned();
    r.map(|r| e.graph().resolve(&r)).unwrap_or_default()
}

#[test]
fn a_bare_name_after_an_enum_glob_is_the_variant() {
    let (e, f) = engine();
    let t = resolves_to(&e, f, "Auto }");
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(
        (t[0].kind, t[0].container.as_deref()),
        (SymbolKind::Variant, Some("When"))
    );
}

#[test]
fn variant_usages_include_the_glob_uses() {
    let (e, f) = engine();
    let lines: Vec<usize> = e
        .graph()
        .usages(&variant(&e, "Never"))
        .iter()
        .map(|u| e.line_of(f, u.start_byte).unwrap().0 + 1)
        .collect();
    assert_eq!(lines, vec![9], "{lines:?}");
}

#[test]
fn an_enum_glob_does_not_claim_a_name_the_enum_lacks() {
    let (e, f) = engine();
    // `Ok(1)` after `use self::Kind::*`: Kind has no Ok, so the glob is not it
    let t = resolves_to(&e, f, "Ok(1)");
    assert!(t.iter().all(|d| d.kind != SymbolKind::Variant), "{t:?}");
    assert!(
        t.iter().all(|d| d.module.as_deref() != Some("self::Kind")),
        "glob import claimed Ok: {t:?}"
    );
}

#[test]
fn a_glob_of_an_enum_outside_the_project_stays_opaque() {
    let (e, _f) = engine();
    let d: Vec<String> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(!d.iter().any(|m| m.contains("`Less`")), "{d:?}");
}
