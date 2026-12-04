// `self` / `super` path keywords and the `Self` type are uses of what they
// name (the rust-analyzer convention): find-usages lists them, tagged
// "keyword". They are navigation only: rename never rewrites them, and they
// never keep an item alive for the unused inspection.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

fn project(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cortex_kw_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in files {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    root
}

fn usages(
    a: &Agent,
    root: &Path,
    rel: &str,
    needle: &str,
    off: usize,
) -> Vec<(String, Option<&'static str>)> {
    let path = root.join(rel);
    let f = a.id_of(path.to_str().unwrap()).unwrap();
    let src = fs::read_to_string(&path).unwrap();
    let at = src.find(needle).unwrap_or_else(|| panic!("{needle}")) + off;
    a.find_usages(f, at)
        .into_iter()
        .map(|l| (l.snippet.trim().to_string(), l.kind))
        .collect()
}

const TREE: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    ("src/lib.rs", "pub mod routing;\npub mod other;\n"),
    (
        "src/routing/mod.rs",
        "mod route;\nuse self::route::Route;\npub struct Thing;\n#[cfg(test)]\nmod tests {\n    use super::Thing;\n}\n",
    ),
    (
        "src/routing/route.rs",
        "use super::Thing;\npub struct Route;\npub(super) fn helper() {}\n",
    ),
    ("src/other.rs", "use self::inner::X;\nmod inner { pub struct X; }\n"),
];

#[test]
fn self_and_super_paths_are_uses_of_the_module_they_name() {
    let root = project("mods", TREE);
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let u = usages(&a, &root, "src/lib.rs", "routing;", 0);
    let kw: Vec<&String> = u
        .iter()
        .filter(|(_, k)| *k == Some("keyword"))
        .map(|(s, _)| s)
        .collect();
    // `use self::..` in routing/mod.rs and `use super::..` in routing/route.rs
    assert!(kw.iter().any(|s| s.starts_with("use self::route")), "{u:?}");
    assert!(
        kw.iter().any(|s| s.starts_with("use super::Thing")),
        "{u:?}"
    );
    // `super` inside routing's inline `mod tests` is routing too
    assert_eq!(
        kw.iter()
            .filter(|s| s.starts_with("use super::Thing"))
            .count(),
        2,
        "{u:?}"
    );
    // `pub(super)` in routing/route.rs names routing as well
    assert!(
        kw.iter().any(|s| s.starts_with("pub(super) fn helper")),
        "{u:?}"
    );
    // other.rs's `self` is the module `other`, not routing
    assert!(!kw.iter().any(|s| s.contains("inner")), "{u:?}");
    let _ = fs::remove_dir_all(&root);
}

const TYPES: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    ("src/lib.rs", "mod a;\nmod b;\n"),
    (
        "src/a.rs",
        "pub struct Builder { pub n: u8 }\n\
impl Builder {\n\
\x20   pub fn new() -> Self { Self { n: 0 } }\n\
}\n\
pub struct Other;\n\
impl Other { pub fn make() -> Self { Other } }\n",
    ),
    (
        "src/b.rs",
        "pub struct Builder;\nimpl Builder { pub fn fresh() -> Self { Builder } }\n",
    ),
];

#[test]
fn self_type_is_a_use_of_its_own_impls_type_only() {
    let root = project("types", TYPES);
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let u = usages(&a, &root, "src/a.rs", "Builder { pub n", 0);
    let kw: Vec<&String> = u
        .iter()
        .filter(|(_, k)| *k == Some("keyword"))
        .map(|(s, _)| s)
        .collect();
    // `-> Self` and `Self { n: 0 }` on one line: line granularity, listed once each
    assert!(
        kw.iter().any(|s| s.contains("pub fn new() -> Self")),
        "{u:?}"
    );
    // Other's impl and b.rs's same-named Builder are not uses of a.rs's Builder
    assert!(
        !kw.iter().any(|s| s.contains("make") || s.contains("fresh")),
        "{u:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rename_never_rewrites_self() {
    let root = project("rename", TYPES);
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let path = root.join("src/a.rs");
    let f = a.id_of(path.to_str().unwrap()).unwrap();
    let src = fs::read_to_string(&path).unwrap();
    a.rename(f, src.find("Builder { pub n").unwrap(), "Maker");
    let after = a.source(f);
    assert!(after.contains("pub struct Maker"), "{after}");
    assert!(
        after.contains("-> Self { Self { n: 0 } }"),
        "Self untouched: {after}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn keyword_uses_never_count_toward_liveness() {
    // the outline's usage count (what liveness and "0 uses" notes read) is
    // the plain uses only; keyword entries live in find-usages alone
    let root = project("live", TYPES);
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    let u = usages(&a, &root, "src/a.rs", "Builder { pub n", 0);
    let plain = u
        .iter()
        .filter(|(_, k)| *k != Some("keyword") && *k != Some("import"))
        .count();
    let path = root.join("src/a.rs");
    let count = a
        .outline()
        .into_iter()
        .find(|d| d.name == "Builder" && d.location.path == path.to_str().unwrap())
        .unwrap()
        .usage_count;
    assert_eq!(count, plain, "{u:?}");
    assert!(u.iter().any(|(_, k)| *k == Some("keyword")), "{u:?}");
    let _ = fs::remove_dir_all(&root);
}
