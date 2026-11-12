// a trait's associated type (`type Rejection;`) is used by every impl of
// that trait: its `type Rejection = X;` and the `Self::Rejection` paths in the
// impl. find-usages lists them, tagged "impl";
// they are navigation only, like keyword uses. `Self::Rejection` inside an
// impl means that impl's own type, never a sibling impl's.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

const TREE: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    (
        "src/lib.rs",
        "pub mod ext;\npub mod generic;\npub mod other;\n\
pub trait FromParts {\n\
\x20   type Rejection;\n\
\x20   fn from_parts() -> Result<(), Self::Rejection>;\n\
}\n\
pub trait OptionalFromParts {\n\
\x20   type Rejection;\n\
\x20   type Err;\n\
\x20   fn get() -> Option<Self::Rejection>;\n\
}\n",
    ),
    (
        "src/ext.rs",
        "use crate::{FromParts, OptionalFromParts};\n\
pub struct Ext;\n\
impl FromParts for Ext {\n\
\x20   type Rejection = u8;\n\
\x20   fn from_parts() -> Result<(), Self::Rejection> { Ok(()) }\n\
}\n\
impl OptionalFromParts for Ext {\n\
\x20   type Rejection = u16;\n\
\x20   fn get() -> Option<Self::Rejection> { None }\n\
}\n",
    ),
    // through a generic bound: only the bound trait's associated type, and
    // nothing for an outside trait's
    (
        "src/generic.rs",
        "use crate::FromParts;\n\
pub fn via<E: FromParts>() -> Option<E::Rejection> { None }\n\
pub fn outside<S: std::str::FromStr>() -> Option<S::Err> { None }\n",
    ),
    // a same-named trait elsewhere: its impls are not uses of crate::FromParts
    (
        "src/other.rs",
        "pub trait FromParts { type Rejection; }\n\
pub struct O;\n\
impl FromParts for O { type Rejection = (); }\n",
    ),
];

fn load(tag: &str) -> (Agent, PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_assoc_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in TREE {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let mut a = Agent::new();
    a.load_project(root.to_str().unwrap());
    (a, root)
}

fn at(a: &Agent, root: &Path, rel: &str, needle: &str) -> (cortex_core::FileId, usize) {
    let path = root.join(rel);
    let f = a.id_of(path.to_str().unwrap()).unwrap();
    let src = fs::read_to_string(&path).unwrap();
    (f, src.find(needle).unwrap_or_else(|| panic!("{needle}")))
}

fn usages(
    a: &Agent,
    root: &Path,
    rel: &str,
    needle: &str,
) -> Vec<(String, Option<&'static str>)> {
    let (f, b) = at(a, root, rel, needle);
    a.find_usages(f, b)
        .into_iter()
        .map(|l| (l.snippet.trim().to_string(), l.kind))
        .collect()
}

#[test]
fn a_trait_assoc_type_lists_its_impls() {
    let (a, root) = load("list");
    let u = usages(&a, &root, "src/lib.rs", "Rejection;\n    fn from_parts");
    let tagged: Vec<&str> = u
        .iter()
        .filter(|(_, k)| *k == Some("impl"))
        .map(|(s, _)| s.as_str())
        .collect();
    assert!(tagged.contains(&"type Rejection = u8;"), "{u:?}");
    assert!(
        tagged.contains(&"fn from_parts() -> Result<(), Self::Rejection> { Ok(()) }"),
        "{u:?}"
    );
    // the trait's own `Self::Rejection` resolves to it: a plain use
    assert!(
        u.contains(&(
            "fn from_parts() -> Result<(), Self::Rejection>;".to_string(),
            None
        )),
        "{u:?}"
    );
    // not the other trait's impl, not a same-named trait's impl
    assert!(!u.iter().any(|(s, _)| s.contains("u16")), "{u:?}");
    assert!(!u.iter().any(|(s, _)| s.contains("= ()")), "{u:?}");
    assert_eq!(tagged.len(), 2, "{u:?}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn self_assoc_in_an_impl_is_that_impls_type() {
    let (a, root) = load("goto");
    let (f, b) = at(&a, &root, "src/ext.rs", "Rejection> { None }");
    let hits: Vec<String> = a
        .goto_definition(f, b)
        .into_iter()
        .map(|l| l.snippet.trim().to_string())
        .collect();
    assert_eq!(hits, vec!["type Rejection = u16;".to_string()]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_impl_assoc_type_lists_only_its_own_impls_uses() {
    let (a, root) = load("own");
    let u = usages(&a, &root, "src/ext.rs", "Rejection = u8");
    assert!(
        !u.iter().any(|(s, _)| s.contains("Option<Self::Rejection>")),
        "{u:?}"
    );
    assert!(
        u.iter()
            .any(|(s, _)| s.contains("Result<(), Self::Rejection> { Ok")),
        "{u:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rename_leaves_the_impls_alone() {
    let (mut a, root) = load("rename");
    let (f, b) = at(&a, &root, "src/lib.rs", "Rejection;\n    fn from_parts");
    a.rename(f, b, "Error");
    let (e, _) = at(&a, &root, "src/ext.rs", "pub struct");
    assert!(
        a.source(e).contains("type Rejection = u8;"),
        "{}",
        a.source(e)
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_bound_assoc_type_is_the_bound_traits() {
    let (a, root) = load("bound");
    let snip = |needle: &str| -> Vec<String> {
        let (f, b) = at(&a, &root, "src/generic.rs", needle);
        a.goto_definition(f, b)
            .into_iter()
            .map(|l| {
                format!(
                    "{} {}",
                    l.path.rsplit('/').next().unwrap(),
                    l.snippet.trim()
                )
            })
            .collect()
    };
    assert_eq!(
        snip("Rejection> { None }"),
        vec!["lib.rs type Rejection;".to_string()]
    );
    assert!(snip("Err> { None }").is_empty());
    let _ = fs::remove_dir_all(&root);
}
