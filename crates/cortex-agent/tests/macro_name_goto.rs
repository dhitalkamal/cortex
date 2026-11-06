// a macro invoked by name never resolves to a module of that name: the two
// live in different namespaces (`mod json;` next to `json!(..)`).
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

#[test]
fn a_macro_name_skips_a_same_named_module() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "mod json;\nuse serde_json::json;\n"),
        (
            "src/json.rs",
            "use super::*;\nfn f() { let _ = json!(1); }\n",
        ),
    ]);
    let got = p.goto("src/json.rs", "let _ = |json!(1)");
    assert!(got.iter().all(|(path, _)| path != "src/json.rs"), "{got:?}");
}
