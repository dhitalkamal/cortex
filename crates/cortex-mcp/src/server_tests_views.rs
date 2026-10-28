// tests for the compact one-line-per-item text output of the diagnostics tool.
use super::*;

fn fixture_root() -> String {
    format!("{}/fixtures/diag", env!("CARGO_MANIFEST_DIR"))
}

// expected line from the engine's item, path made relative to `root`
fn expected_line(root: Option<&str>, d: &cortex_agent::DiagnosticInfo) -> String {
    let path = match root {
        Some(r) => d
            .location
            .path
            .strip_prefix(&format!("{r}/"))
            .unwrap_or_else(|| panic!("not under root: {}", d.location.path))
            .to_string(),
        None => d.location.path.clone(),
    };
    let msg = d.message.split_whitespace().collect::<Vec<_>>().join(" ");
    format!(
        "{path}:{}:{}: {}: {msg}",
        d.location.line, d.location.column, d.severity
    )
}

// engine order is not guaranteed stable, so compare sorted
fn sorted(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.lines().map(str::to_string).collect();
    v.sort();
    v
}

#[test]
fn project_diagnostics_are_relative_one_line_each() {
    let root = fixture_root();
    let mut agent = Agent::new();
    agent.load_project(&root);
    let diags = agent.diagnostics();
    assert!(
        diags.iter().any(|d| d.location.path.ends_with("bad.rs")),
        "fixture needs a diagnostic in bad.rs: {diags:?}"
    );
    let expected: Vec<String> = diags
        .iter()
        .map(|d| expected_line(Some(&root), d))
        .collect();

    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let out = server.dispatch("diagnostics", &json!({})).unwrap();

    assert_eq!(sorted(&out), sorted(&expected.join("\n")));
    assert!(
        !out.ends_with('\n') && !out.trim_start().starts_with('['),
        "{out}"
    );
    assert!(out.lines().any(|l| l.starts_with("src/bad.rs:")), "{out}");
    assert!(out.lines().all(|l| !l.contains(&root)), "{out}");
}

#[test]
fn open_file_diagnostics_keep_path_unchanged() {
    let text = "fn a() -> i32 {\n    nope()\n}\n";
    let mut agent = Agent::new();
    agent.open("src/m.rs", text);
    let diags = agent.diagnostics();
    assert!(!diags.is_empty(), "expected an unresolved diagnostic");
    let expected: Vec<String> = diags.iter().map(|d| expected_line(None, d)).collect();

    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "src/m.rs", "text": text }))
        .unwrap();
    let out = server.dispatch("diagnostics", &json!({})).unwrap();

    assert_eq!(sorted(&out), sorted(&expected.join("\n")));
    assert!(out.lines().all(|l| l.starts_with("src/m.rs:")), "{out}");
}

#[test]
fn no_diagnostics_is_exactly_no_results() {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({ "path": "ok.rs", "text": "pub fn fine() -> i32 { 1 }\n" }),
        )
        .unwrap();
    let out = server.dispatch("diagnostics", &json!({})).unwrap();
    assert_eq!(out, "no results");
}
