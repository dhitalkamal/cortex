// tests for the compact text card returned by the context tool.
use super::*;

fn fixture_root() -> String {
    format!("{}/fixtures/compact", env!("CARGO_MANIFEST_DIR"))
}

fn util_path() -> String {
    format!("{}/src/util.rs", fixture_root())
}

// path made relative to root when given
fn rel(root: Option<&str>, path: &str) -> String {
    match root {
        Some(r) => path
            .strip_prefix(&format!("{r}/"))
            .unwrap_or_else(|| panic!("not under root: {path}"))
            .to_string(),
        None => path.to_string(),
    }
}

// expected 'path:line:col: snippet' usage line
fn usage_line(root: Option<&str>, l: &cortex_agent::Location) -> String {
    let snippet = l.snippet.split_whitespace().collect::<Vec<_>>().join(" ");
    let tag = l.kind.map(|k| format!("[{k}] ")).unwrap_or_default();
    format!(
        "{}:{}:{}: {tag}{snippet}",
        rel(root, &l.path),
        l.line,
        l.column
    )
}

// (line 1, line 2, sorted usage lines) derived from the engine's card
fn expected(root: Option<&str>, c: &cortex_agent::SymbolContext) -> (String, String, Vec<String>) {
    let sig = c.signature.split_whitespace().collect::<Vec<_>>().join(" ");
    let d = &c.defined_at;
    let at = format!("defined at {}:{}:{}", rel(root, &d.path), d.line, d.column);
    let mut usages: Vec<String> = c.usages.iter().map(|u| usage_line(root, u)).collect();
    usages.sort();
    (sig, at, usages)
}

fn check(out: &str, exp: &(String, String, Vec<String>)) {
    assert!(!out.ends_with('\n'), "{out:?}");
    let lines: Vec<&str> = out.split('\n').collect();
    assert!(lines.len() >= 2, "{out}");
    assert_eq!(lines[0], exp.0, "{out}");
    assert_eq!(lines[1], exp.1, "{out}");
    let mut usages: Vec<String> = lines[2..].iter().map(|s| s.to_string()).collect();
    usages.sort();
    assert_eq!(usages, exp.2, "{out}");
}

#[test]
fn project_context_is_compact_card_with_relative_paths() {
    let root = fixture_root();
    let mut agent = Agent::new();
    agent.load_project(&root);
    let f = agent.id_of(&util_path()).expect("util.rs loaded");
    let b = agent.locate(f, "helper").expect("helper defined");
    let card = agent.context(f, b).expect("helper has a card");
    assert!(card.usages.len() >= 2, "fixture needs usages: {card:?}");
    let exp = expected(Some(&root), &card);

    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let out = server
        .dispatch(
            "context",
            &json!({ "path": util_path(), "symbol": "helper" }),
        )
        .unwrap();

    check(&out, &exp);
    assert_eq!(out.lines().count(), 2 + card.usages.len(), "{out}");
    let second = out.lines().nth(1).unwrap();
    assert!(second.starts_with("defined at src/util.rs:"), "{out}");
    assert!(!out.contains(&root), "{out}");
    assert!(!out.trim_start().starts_with('{'), "{out}");
}

#[test]
fn open_file_context_keeps_path_unchanged() {
    let text = "fn solo() {}\nfn user() {\n    solo();\n}\n";
    let mut agent = Agent::new();
    let f = agent.open("src/m.rs", text);
    let b = agent.locate(f, "solo").expect("solo defined");
    let card = agent.context(f, b).expect("solo has a card");
    let exp = expected(None, &card);

    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "src/m.rs", "text": text }))
        .unwrap();
    let out = server
        .dispatch("context", &json!({ "path": "src/m.rs", "symbol": "solo" }))
        .unwrap();

    check(&out, &exp);
    let second = out.lines().nth(1).unwrap();
    assert!(second.starts_with("defined at src/m.rs:"), "{out}");
    assert!(out.lines().count() >= 3, "{out}");
}

#[test]
fn zero_usage_exported_symbol_yields_two_lines_and_a_note() {
    let root = fixture_root();
    let mut agent = Agent::new();
    agent.load_project(&root);
    let f = agent.id_of(&util_path()).expect("util.rs loaded");
    let b = agent.locate(f, "lonely").expect("lonely defined");
    let card = agent.context(f, b).expect("lonely has a card");
    assert!(card.usages.is_empty(), "{card:?}");
    let exp = expected(Some(&root), &card);

    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    let out = server
        .dispatch(
            "context",
            &json!({ "path": util_path(), "symbol": "lonely" }),
        )
        .unwrap();

    // `lonely` is exported API with no uses: the card says why
    assert_eq!(
        out,
        format!("{}\n{}\nno visible uses: exported", exp.0, exp.1)
    );
    assert_eq!(out.lines().count(), 3, "{out}");
}

#[test]
fn unknown_symbol_is_an_error() {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({ "path": "m.rs", "text": "fn solo() {}\n" }),
        )
        .unwrap();
    // the name exists nowhere, so no card can be built
    let err = server
        .dispatch("context", &json!({ "path": "m.rs", "symbol": "ghost" }))
        .expect_err("unknown symbol must error");
    assert!(
        err.contains("symbol not found") || err.contains("no symbol named ghost"),
        "{err}"
    );
}
