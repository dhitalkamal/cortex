// a fn item has no methods of its own: `handler.into_service()` on a fn can
// only call a method of a blanket impl (`impl<H: Handler> Ext for H`). Those
// calls are exact uses of that impl's method, and the trait's declaration
// lists the impl method and its calls, tagged "impl" (axum's
// HandlerWithoutStateExt::into_service).
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

const TREE: &[(&str, &str)] = &[
    ("Cargo.toml", "[package]\nname = \"app\"\n"),
    (
        "src/lib.rs",
        "pub mod use_it;\n\
pub trait Handler {}\n\
pub trait HandlerExt: Handler {\n\
\x20   fn into_service(self) -> u8;\n\
}\n\
impl<H> HandlerExt for H\n\
where\n\
\x20   H: Handler,\n\
{\n\
\x20   fn into_service(self) -> u8 { 0 }\n\
}\n\
pub struct Router;\n\
impl Router {\n\
\x20   pub fn into_service(self) -> u8 { 1 }\n\
}\n",
    ),
    (
        "src/use_it.rs",
        "use crate::HandlerExt;\n\
async fn handler() {}\n\
fn a() {\n\
\x20   let _ = handler.into_service();\n\
}\n\
fn b(r: crate::Router) {\n\
\x20   let _ = r.into_service();\n\
}\n",
    ),
];

fn load(tag: &str) -> (Agent, PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_blanket_{tag}_{}", std::process::id()));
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
fn a_call_on_a_fn_item_goes_to_the_blanket_impl() {
    let (a, root) = load("goto");
    let (f, b) = at(&a, &root, "src/use_it.rs", "into_service();\n}\nfn b");
    let hits: Vec<String> = a
        .goto_definition(f, b)
        .into_iter()
        .map(|l| l.snippet.trim().to_string())
        .collect();
    assert_eq!(hits, vec!["fn into_service(self) -> u8 { 0 }".to_string()]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_blanket_method_lists_the_call_exactly() {
    let (a, root) = load("exact");
    let u = usages(&a, &root, "src/lib.rs", "into_service(self) -> u8 { 0 }");
    assert!(
        u.contains(&("let _ = handler.into_service();".to_string(), None)),
        "{u:?}"
    );
    // a typed receiver's own method is never an exact use of this one
    assert!(
        !u.iter()
            .any(|(s, k)| s.contains("= r.into_service") && k.is_none()),
        "{u:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_trait_declaration_lists_the_impl_and_its_calls() {
    let (a, root) = load("trait");
    let u = usages(&a, &root, "src/lib.rs", "into_service(self) -> u8;");
    let tagged: Vec<&str> = u
        .iter()
        .filter(|(_, k)| *k == Some("impl"))
        .map(|(s, _)| s.as_str())
        .collect();
    assert!(
        tagged.contains(&"fn into_service(self) -> u8 { 0 }"),
        "{u:?}"
    );
    assert!(tagged.contains(&"let _ = handler.into_service();"), "{u:?}");
    assert!(
        !tagged.iter().any(|s| s.contains("= r.into_service")),
        "{u:?}"
    );
    let _ = fs::remove_dir_all(&root);
}
