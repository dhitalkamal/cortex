// a facade crate re-exports other workspace crates under a new name
// (`pub extern crate grep_printer as printer;` in ripgrep's `grep`, or
// `pub use my_regex as regex;`), so `facade::printer::JSON` is grep_printer's
// `JSON`. The aliased crate's modules are reachable under the alias.
use cortex_core::{Engine, Symbol, SymbolKind, SymbolRole};

const APP: &str = "use facade::printer::sink::Sink;\n\
fn a(_: Sink) -> facade::printer::JSON {\n\
\x20   let _b = facade::regex::Builder::new();\n\
\x20   facade::printer::JSON\n\
}\n";

fn engine() -> Engine {
    let builder =
        "pub struct Builder;\nimpl Builder {\n    pub fn new() -> Builder { Builder }\n}\n";
    let mut e = Engine::new();
    e.load_files(
        [
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"facade\", \"printer\", \"regex\", \"pcre\", \"app\"]\n",
            ),
            ("facade/Cargo.toml", "[package]\nname = \"facade\"\n"),
            (
                "facade/src/lib.rs",
                "pub extern crate my_printer as printer;\npub use my_regex as regex;\n",
            ),
            ("printer/Cargo.toml", "[package]\nname = \"my-printer\"\n"),
            ("printer/src/lib.rs", "pub mod sink;\npub struct JSON;\n"),
            ("printer/src/sink.rs", "pub struct Sink;\n"),
            ("regex/Cargo.toml", "[package]\nname = \"my-regex\"\n"),
            // re-exported from a submodule, as grep-regex does
            (
                "regex/src/lib.rs",
                "mod matcher;\npub use crate::matcher::Builder;\n",
            ),
            ("regex/src/matcher.rs", builder),
            ("pcre/Cargo.toml", "[package]\nname = \"my-pcre\"\n"),
            ("pcre/src/lib.rs", builder),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("app/src/lib.rs", APP),
        ]
        .into_iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect(),
    );
    e
}

// what the reference at the n-th occurrence of `needle` in APP resolves to,
// as (path, kind)
fn resolves(e: &Engine, needle: &str, nth: usize) -> Vec<(String, SymbolKind)> {
    let f = e.id_of("app/src/lib.rs").unwrap();
    let at = APP.match_indices(needle).nth(nth).unwrap().0;
    let r: Symbol = e.graph().symbol_at(f, at).cloned().unwrap();
    e.graph()
        .resolve(&r)
        .iter()
        .map(|d| (e.path_of(d.file).unwrap_or_default().to_string(), d.kind))
        .collect()
}

#[test]
fn an_extern_crate_alias_path_reaches_the_crate() {
    let e = engine();
    let want = vec![("printer/src/lib.rs".to_string(), SymbolKind::Struct)];
    // the return type and the value
    assert_eq!(resolves(&e, "JSON", 0), want);
    assert_eq!(resolves(&e, "JSON", 1), want);
}

#[test]
fn a_use_alias_path_narrows_the_member() {
    let e = engine();
    assert_eq!(
        resolves(&e, "new", 0),
        vec![("regex/src/matcher.rs".to_string(), SymbolKind::Method)]
    );
}

#[test]
fn an_import_through_the_alias_reaches_a_submodule_item() {
    let e = engine();
    assert_eq!(
        resolves(&e, "Sink)", 0),
        vec![("printer/src/sink.rs".to_string(), SymbolKind::Struct)]
    );
}

#[test]
fn the_aliased_items_list_the_facade_uses() {
    let e = engine();
    let json = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "JSON" && d.role == SymbolRole::Def)
        .unwrap();
    let app = e.id_of("app/src/lib.rs").unwrap();
    let n = e
        .graph()
        .usages(&json)
        .iter()
        .filter(|u| u.file == app)
        .count();
    assert_eq!(n, 2);
}
