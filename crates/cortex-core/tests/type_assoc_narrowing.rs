// `Type::new()` when two crates of a workspace each define a `Type` (ripgrep
// has two RegexMatcherBuilders, in grep-regex and grep-pcre2) and re-export it
// at the crate root: the call reaches the `Type` the file actually imports,
// not every same-named type's `new`.
use cortex_core::{Engine, SymbolKind};

fn engine() -> Engine {
    let files = [
        ("regex/Cargo.toml", "[package]\nname = \"grep-regex\"\n"),
        (
            "regex/src/lib.rs",
            "mod matcher;\npub use crate::matcher::Builder;\n",
        ),
        (
            "regex/src/matcher.rs",
            "pub struct Builder;\nimpl Builder {\n    pub fn new() -> Builder { Builder }\n}\n",
        ),
        ("pcre2/Cargo.toml", "[package]\nname = \"grep-pcre2\"\n"),
        (
            "pcre2/src/lib.rs",
            "mod matcher;\npub use crate::matcher::Builder;\n",
        ),
        (
            "pcre2/src/matcher.rs",
            "pub struct Builder;\nimpl Builder {\n    pub fn new() -> Builder { Builder }\n}\n",
        ),
        ("printer/Cargo.toml", "[package]\nname = \"grep-printer\"\n"),
        (
            "printer/src/lib.rs",
            "use grep_regex::Builder;\nfn json() { let _ = Builder::new(); }\n",
        ),
    ];
    let mut e = Engine::new();
    e.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    e
}

fn new_in(e: &Engine, path: &str) -> cortex_core::Symbol {
    let f = e.id_of(path).unwrap();
    e.graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == f && d.name == "new" && d.kind == SymbolKind::Method)
        .unwrap()
}

#[test]
fn type_new_reaches_only_the_imported_types_method() {
    let e = engine();
    let users = |path: &str| -> Vec<String> {
        e.graph()
            .usages(&new_in(&e, path))
            .iter()
            .map(|u| e.path_of(u.file).unwrap())
            .collect()
    };
    assert_eq!(users("regex/src/matcher.rs"), vec!["printer/src/lib.rs"]);
    assert!(
        users("pcre2/src/matcher.rs").is_empty(),
        "{:?}",
        users("pcre2/src/matcher.rs")
    );
}
