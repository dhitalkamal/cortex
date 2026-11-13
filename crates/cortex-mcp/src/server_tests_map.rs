// tests for the compact text output of the outline and overview tools.
use super::*;

fn fixture(name: &str) -> String {
    format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

// path made relative to `root` when there is one
fn rel(root: Option<&str>, path: &str) -> String {
    match root {
        Some(r) => path
            .strip_prefix(&format!("{r}/"))
            .unwrap_or_else(|| panic!("not under root: {path}"))
            .to_string(),
        None => path.to_string(),
    }
}

// engine order is not guaranteed stable, so compare sorted
fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn outline_lines(agent: &Agent, root: Option<&str>) -> Vec<String> {
    agent
        .outline()
        .iter()
        .map(|d| {
            let why = match (d.usage_count, d.reached) {
                (0, Some(r)) => format!(", {r}"),
                _ => String::new(),
            };
            format!(
                "{}:{}: {} {} ({} uses{why})",
                rel(root, &d.location.path),
                d.location.line,
                d.kind,
                d.name,
                d.usage_count
            )
        })
        .collect()
}

// expected overview text: sorted file lines, then the problems line last
fn overview_text(agent: &Agent, root: Option<&str>) -> Vec<String> {
    let ov = agent.overview();
    let mut lines: Vec<String> = ov
        .files
        .iter()
        .map(|f| {
            let syms: Vec<String> = f
                .symbols
                .iter()
                .map(|s| format!("{} {}", s.kind, s.name))
                .collect();
            let mut line = if syms.is_empty() {
                format!("{}: (no definitions)", rel(root, &f.path))
            } else {
                format!("{}: {}", rel(root, &f.path), syms.join(", "))
            };
            if !f.depends_on.is_empty() {
                let deps: Vec<String> = f.depends_on.iter().map(|d| rel(root, d)).collect();
                line.push_str(&format!(" | deps: {}", deps.join(", ")));
            }
            line
        })
        .collect();
    lines.sort();
    lines.push(format!("problems: {}", ov.problem_count));
    lines
}

// split actual output into sorted file lines plus the trailing problems line
fn split_overview(out: &str) -> Vec<String> {
    let mut lines = lines_of(out);
    let last = lines.pop().expect("empty overview output");
    lines.sort();
    lines.push(last);
    lines
}

fn load(server: &mut Server, root: &str) {
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
}

#[test]
fn project_outline_is_relative_one_line_per_definition() {
    let root = fixture("compact");
    let mut agent = Agent::new();
    agent.load_project(&root);
    let expected = sorted(outline_lines(&agent, Some(&root)));
    assert!(!expected.is_empty(), "fixture should define symbols");

    let mut server = Server::new();
    load(&mut server, &root);
    let out = server.dispatch("outline", &json!({})).unwrap();

    assert_eq!(sorted(lines_of(&out)), expected);
    assert!(out.lines().all(|l| !l.contains(&root)), "{out}");
    assert!(out.lines().all(|l| l.contains(" uses")), "{out}");
    assert!(!out.trim_start().starts_with('['), "{out}");
}

#[test]
fn open_file_outline_keeps_path_and_uses_plural_for_one_and_zero() {
    let text = "pub fn used() -> i32 { 1 }\npub fn caller() -> i32 { used() }\n";
    let mut agent = Agent::new();
    agent.open("src/m.rs", text);
    let expected = sorted(outline_lines(&agent, None));

    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "src/m.rs", "text": text }))
        .unwrap();
    let out = server.dispatch("outline", &json!({})).unwrap();

    assert_eq!(sorted(lines_of(&out)), expected);
    assert!(out.lines().all(|l| l.starts_with("src/m.rs:")), "{out}");
    assert!(out.lines().any(|l| l.ends_with("used (1 uses)")), "{out}");
    assert!(out.lines().any(|l| l.ends_with("caller (0 uses)")), "{out}");
}

#[test]
fn empty_outline_is_exactly_no_results() {
    let mut server = Server::new();
    let out = server.dispatch("outline", &json!({})).unwrap();
    assert_eq!(out, "no results");
}

#[test]
fn project_overview_lists_symbols_and_relative_deps_then_problems() {
    let root = fixture("compact");
    let mut agent = Agent::new();
    agent.load_project(&root);
    let ov = agent.overview();
    assert!(
        ov.files.iter().any(|f| !f.depends_on.is_empty()),
        "fixture needs a file with deps: {ov:?}"
    );
    let expected = overview_text(&agent, Some(&root));

    let mut server = Server::new();
    load(&mut server, &root);
    let out = server.dispatch("overview", &json!({})).unwrap();

    assert_eq!(split_overview(&out), expected);
    assert!(out.lines().any(|l| l.contains(" | deps: ")), "{out}");
    assert!(out.lines().all(|l| !l.contains(&root)), "{out}");
    assert!(
        !out.ends_with('\n') && !out.trim_start().starts_with('{'),
        "{out}"
    );
}

#[test]
fn overview_reports_problem_count_on_last_line() {
    let root = fixture("diag");
    let mut agent = Agent::new();
    agent.load_project(&root);
    let problems = agent.overview().problem_count;
    assert!(problems > 0, "diag fixture should have problems");
    let expected = overview_text(&agent, Some(&root));

    let mut server = Server::new();
    load(&mut server, &root);
    let out = server.dispatch("overview", &json!({})).unwrap();

    assert_eq!(split_overview(&out), expected);
    assert_eq!(
        out.lines().last(),
        Some(format!("problems: {problems}").as_str()),
        "{out}"
    );
}

#[test]
fn file_without_symbols_prints_no_definitions_and_no_deps_segment() {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({ "path": "empty.rs", "text": "// nothing here\n" }),
        )
        .unwrap();
    let out = server.dispatch("overview", &json!({})).unwrap();
    assert_eq!(out, "empty.rs: (no definitions)\nproblems: 0");
}

#[test]
fn overview_with_nothing_loaded_is_just_problems_zero() {
    let mut server = Server::new();
    let out = server.dispatch("overview", &json!({})).unwrap();
    assert_eq!(out, "problems: 0");
}

// a 0-use def that something outside the graph reaches must not read as dead
#[test]
fn outline_and_context_explain_zero_use_reached_defs() {
    let text = "#[test]\nfn works() {}\nfn main() {}\nfn lonely() {}\n";
    let mut server = Server::new();
    server
        .dispatch("open_file", &json!({ "path": "src/m.rs", "text": text }))
        .unwrap();
    let out = server.dispatch("outline", &json!({})).unwrap();
    assert!(
        out.lines()
            .any(|l| l.ends_with("works (0 uses, attribute)")),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|l| l.ends_with("main (0 uses, entry point)")),
        "{out}"
    );
    assert!(out.lines().any(|l| l.ends_with("lonely (0 uses)")), "{out}");

    let card = server
        .dispatch("context", &json!({ "path": "src/m.rs", "symbol": "works" }))
        .unwrap();
    assert!(
        card.lines().any(|l| l == "no visible uses: attribute"),
        "{card}"
    );
    let plain = server
        .dispatch(
            "context",
            &json!({ "path": "src/m.rs", "symbol": "lonely" }),
        )
        .unwrap();
    assert!(!plain.contains("no visible uses"), "{plain}");

    let usages = server
        .dispatch(
            "find_usages",
            &json!({ "path": "src/m.rs", "symbol": "works" }),
        )
        .unwrap();
    assert_eq!(usages, "no results (reached implicitly: attribute)");
    let none = server
        .dispatch(
            "find_usages",
            &json!({ "path": "src/m.rs", "symbol": "lonely" }),
        )
        .unwrap();
    assert_eq!(none, "no results");
}
