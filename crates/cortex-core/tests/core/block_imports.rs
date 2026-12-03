// a `use` inside a fn body is followed like a module-level one: the name
// reaches the definition behind it (through a crate's `pub use` too), so
// `Builder::new()` narrows to that type's `new`. ripgrep's test code does
// `use grep_regex::RegexMatcherBuilder;` in a fn, and grep-pcre2 has a
// same-named builder.
use cortex_core::{Engine, Symbol, SymbolKind};

const USER: &str = "pub struct Write;\n\
fn t() {\n\
\x20   use my_regex::Builder;\n\
\x20   let b = Builder::new();\n\
}\n\
fn io() {\n\
\x20   use std::io::Write;\n\
\x20   let _ = Write;\n\
}\n";

fn engine() -> Engine {
    let mut e = Engine::new();
    e.load_files(
        [
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"regex\", \"pcre\", \"app\"]\n",
            ),
            ("regex/Cargo.toml", "[package]\nname = \"my-regex\"\n"),
            (
                "regex/src/lib.rs",
                "mod matcher;\npub use crate::matcher::Builder;\n",
            ),
            (
                "regex/src/matcher.rs",
                "pub struct Builder;\nimpl Builder {\n    pub fn new() -> Builder { Builder }\n}\n",
            ),
            ("pcre/Cargo.toml", "[package]\nname = \"my-pcre\"\n"),
            (
                "pcre/src/lib.rs",
                "pub struct Builder;\nimpl Builder {\n    pub fn new() -> Builder { Builder }\n}\n",
            ),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("app/src/lib.rs", USER),
        ]
        .into_iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect(),
    );
    e
}

fn path_of(e: &Engine, s: &Symbol) -> String {
    e.path_of(s.file).unwrap_or_default().to_string()
}

#[test]
fn a_block_import_reaches_the_reexported_type() {
    let e = engine();
    let f = e.id_of("app/src/lib.rs").unwrap();
    let at = USER.find("Builder::new").unwrap();
    let r = e.graph().symbol_at(f, at).cloned().unwrap();
    let t = e.graph().resolve(&r);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].kind, SymbolKind::Struct);
    assert_eq!(path_of(&e, &t[0]), "regex/src/matcher.rs");
}

#[test]
fn the_member_narrows_to_that_type() {
    let e = engine();
    let f = e.id_of("app/src/lib.rs").unwrap();
    let at = USER.find("new()").unwrap();
    let r = e.graph().symbol_at(f, at).cloned().unwrap();
    let hits: Vec<String> = e
        .graph()
        .resolve(&r)
        .iter()
        .map(|d| path_of(&e, d))
        .collect();
    assert_eq!(hits, vec!["regex/src/matcher.rs".to_string()]);
}

// a block import of an outside name still binds to the import: the
// project's own `Write` must not be what it means
#[test]
fn an_external_block_import_still_binds_locally() {
    let e = engine();
    let f = e.id_of("app/src/lib.rs").unwrap();
    let at = USER.find("Write;\n}").unwrap();
    let r = e.graph().symbol_at(f, at).cloned().unwrap();
    let t = e.graph().resolve(&r);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].role, cortex_core::SymbolRole::Import);
}

#[test]
fn a_followed_block_import_is_not_unused() {
    let e = engine();
    let unused: Vec<String> = e
        .diagnostics()
        .into_iter()
        .filter(|d| e.path_of(d.file).as_deref() == Some("app/src/lib.rs"))
        .map(|d| d.message)
        .collect();
    assert!(!unused.iter().any(|m| m.contains("Builder")), "{unused:?}");
}
