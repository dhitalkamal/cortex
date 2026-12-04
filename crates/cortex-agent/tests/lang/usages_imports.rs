// find_usages lists call sites, then the import lines that bring the def in,
// tagged kind "import". call sites carry no kind, so their json is unchanged.
use cortex_agent::Agent;

#[test]
fn find_usages_appends_tagged_import_lines_after_calls() {
    let mut agent = Agent::new();
    let scope = agent.open("src/scope.rs", "pub fn helper() -> i32 { 1 }\n");
    agent.open("src/symbols.rs", "pub(crate) use crate::scope::helper;\n");
    agent.open(
        "src/user.rs",
        "use crate::symbols::helper;\nfn run() -> i32 { helper() }\n",
    );

    let byte = agent.locate(scope, "helper").unwrap();
    let hits = agent.find_usages(scope, byte);
    let shape: Vec<(String, usize, Option<&str>)> = hits
        .iter()
        .map(|l| (l.path.clone(), l.line, l.kind))
        .collect();
    assert_eq!(
        shape,
        vec![
            ("src/user.rs".to_string(), 2, None),
            ("src/symbols.rs".to_string(), 1, Some("import")),
            ("src/user.rs".to_string(), 1, Some("import")),
        ]
    );

    let json = serde_json::to_value(&hits).unwrap();
    assert!(
        json[0].get("kind").is_none(),
        "call sites keep their old json"
    );
    assert_eq!(json[1]["kind"], "import");
}
