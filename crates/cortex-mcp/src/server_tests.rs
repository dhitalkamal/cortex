// tests for the compact one-line-per-hit text output of the location tools.
use super::*;
use cortex_agent::Location;

const TOOLS: [&str; 4] = ["find_usages", "callers", "callees", "goto_definition"];

fn fixture_root() -> String {
    format!("{}/fixtures/compact", env!("CARGO_MANIFEST_DIR"))
}

fn loaded(root: &str) -> Server {
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    server
}

// the engine's own answer, used to derive line, column and snippet
fn oracle() -> Agent {
    let mut agent = Agent::new();
    agent.load_project(&fixture_root());
    agent
}

// expected compact line for a hit, with the engine's absolute path made relative
fn rel_line(loc: &Location) -> String {
    let rel = loc
        .path
        .strip_prefix(&format!("{}/", fixture_root()))
        .unwrap_or_else(|| panic!("fixture path not under root: {}", loc.path));
    let tag = loc.kind.map(|k| format!("[{k}] ")).unwrap_or_default();
    format!(
        "{rel}:{}:{}: {tag}{}",
        loc.line,
        loc.column,
        loc.snippet.trim()
    )
}

// hit order from the engine is not stable across runs, so multi-hit
// results are compared as sorted line sets (the shape is still exact)
fn sorted(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.lines().map(str::to_string).collect();
    v.sort();
    v
}

fn util_path() -> String {
    format!("{}/src/util.rs", fixture_root())
}

#[test]
fn find_usages_is_one_relative_line_per_hit() {
    let agent = oracle();
    let f = agent.id_of(&util_path()).expect("util.rs loaded");
    let byte = agent.locate(f, "helper").expect("helper defined");
    let hits = agent.find_usages(f, byte);
    assert!(hits.len() >= 2, "fixture needs several hits: {hits:?}");
    let expected: Vec<String> = hits.iter().map(rel_line).collect();

    let mut server = loaded(&fixture_root());
    let out = server
        .dispatch(
            "find_usages",
            &json!({ "path": util_path(), "symbol": "helper" }),
        )
        .unwrap();

    assert_eq!(sorted(&out), sorted(&expected.join("\n")));
    assert!(!out.contains("\n\n") && !out.ends_with('\n'));
    assert!(!out.ends_with('\n'));
    assert!(out.lines().all(|l| !l.contains(&fixture_root())), "{out}");
}

#[test]
fn find_usages_tags_import_lines() {
    let mut server = loaded(&fixture_root());
    let out = server
        .dispatch(
            "find_usages",
            &json!({ "path": util_path(), "symbol": "helper" }),
        )
        .unwrap();

    let imports: Vec<&str> = out
        .lines()
        .filter(|l| l.contains("use crate::util::helper"))
        .collect();
    assert_eq!(
        imports,
        vec![
            "src/a.rs:1:18: [import] use crate::util::helper;",
            "src/b.rs:1:18: [import] use crate::util::helper;",
        ],
        "{out}"
    );
    assert!(out
        .lines()
        .filter(|l| !l.contains("use crate"))
        .all(|l| !l.contains("[import]")));
}

#[test]
fn trailing_slash_root_still_gives_relative_paths() {
    let agent = oracle();
    let f = agent.id_of(&util_path()).unwrap();
    let byte = agent.locate(f, "helper").unwrap();
    let expected: Vec<String> = agent.find_usages(f, byte).iter().map(rel_line).collect();

    let mut server = loaded(&format!("{}/", fixture_root()));
    let out = server
        .dispatch(
            "find_usages",
            &json!({ "path": util_path(), "symbol": "helper" }),
        )
        .unwrap();

    assert_eq!(sorted(&out), sorted(&expected.join("\n")));
}

#[test]
fn goto_definition_is_a_single_relative_line() {
    let agent = oracle();
    let f = agent.id_of(&util_path()).unwrap();
    let byte = agent.locate(f, "helper").unwrap();
    let expected: Vec<String> = agent
        .goto_definition(f, byte)
        .iter()
        .map(rel_line)
        .collect();
    assert_eq!(expected.len(), 1, "{expected:?}");

    let mut server = loaded(&fixture_root());
    let out = server
        .dispatch(
            "goto_definition",
            &json!({ "path": util_path(), "symbol": "helper" }),
        )
        .unwrap();

    assert_eq!(out, expected[0]);
}

#[test]
fn callers_uses_def_location_as_compact_lines() {
    let agent = oracle();
    let f = agent.id_of(&util_path()).unwrap();
    let defs = agent.callers(f, "helper");
    assert!(defs.len() >= 2, "{defs:?}");
    let expected: Vec<String> = defs.iter().map(|d| rel_line(&d.location)).collect();

    let mut server = loaded(&fixture_root());
    let out = server
        .dispatch(
            "callers",
            &json!({ "path": util_path(), "symbol": "helper" }),
        )
        .unwrap();

    assert_eq!(sorted(&out), sorted(&expected.join("\n")));
}

#[test]
fn callees_uses_def_location_as_compact_lines() {
    let a_path = format!("{}/src/a.rs", fixture_root());
    let agent = oracle();
    let f = agent.id_of(&a_path).unwrap();
    let defs = agent.callees(f, "run_a");
    assert!(!defs.is_empty(), "{defs:?}");
    let expected: Vec<String> = defs.iter().map(|d| rel_line(&d.location)).collect();

    let mut server = loaded(&fixture_root());
    let out = server
        .dispatch("callees", &json!({ "path": a_path, "symbol": "run_a" }))
        .unwrap();

    assert_eq!(sorted(&out), sorted(&expected.join("\n")));
}

#[test]
fn empty_result_is_exactly_no_results() {
    let mut server = loaded(&fixture_root());
    let out = server
        .dispatch(
            "callers",
            &json!({ "path": util_path(), "symbol": "lonely" }),
        )
        .unwrap();
    assert_eq!(out, "no results");
}

#[test]
fn path_outside_root_stays_as_given() {
    let mut server = loaded(&fixture_root());
    server
        .dispatch(
            "open_file",
            &json!({ "path": "/elsewhere/x.rs", "text": "fn solo() {}\nfn user() { solo(); }\n" }),
        )
        .unwrap();
    let out = server
        .dispatch(
            "find_usages",
            &json!({ "path": "/elsewhere/x.rs", "symbol": "solo" }),
        )
        .unwrap();
    assert!(!out.is_empty() && out != "no results", "{out}");
    assert!(
        out.lines().all(|l| l.starts_with("/elsewhere/x.rs:")),
        "{out}"
    );
}

#[test]
fn open_file_without_project_keeps_paths_unchanged() {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({ "path": "src/m.rs", "text": "fn solo() {}\nfn user() { solo(); }\n" }),
        )
        .unwrap();
    let out = server
        .dispatch(
            "find_usages",
            &json!({ "path": "src/m.rs", "symbol": "solo" }),
        )
        .unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert!(
        !lines.is_empty() && lines.iter().all(|l| l.starts_with("src/m.rs:")),
        "{out}"
    );
    // compact text, not a json array
    assert!(!out.trim_start().starts_with('['), "{out}");
}

#[test]
fn open_file_goto_definition_line_has_path_line_col_snippet() {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({ "path": "m.rs", "text": "fn solo() {}\n" }),
        )
        .unwrap();
    let out = server
        .dispatch(
            "goto_definition",
            &json!({ "path": "m.rs", "symbol": "solo" }),
        )
        .unwrap();
    assert_eq!(out, "m.rs:1:4: fn solo() {}");
}

#[test]
fn indented_hit_snippet_is_trimmed() {
    let mut server = Server::new();
    server
        .dispatch(
            "open_file",
            &json!({ "path": "m.rs", "text": "fn solo() {}\nfn user() {\n    solo();\n}\n" }),
        )
        .unwrap();
    let out = server
        .dispatch("find_usages", &json!({ "path": "m.rs", "symbol": "solo" }))
        .unwrap();
    // raw line 3 is "    solo();": leading spaces must not leak through
    assert!(
        out.lines()
            .any(|l| l.starts_with("m.rs:3:") && l.ends_with(": solo();")),
        "{out}"
    );
    assert!(out.lines().all(|l| !l.contains(":  ")), "{out}");
}

#[test]
fn tools_list_describes_compact_default_and_json_format() {
    let mut server = Server::new();
    let resp = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .unwrap();
    let tools = resp["result"]["tools"].as_array().unwrap();
    for name in TOOLS {
        let t = tools
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("tool {name} missing"));
        let d = t["description"].as_str().unwrap();
        assert!(d.contains("compact"), "{name}: {d}");
        assert!(d.contains("format=\"json\""), "{name}: {d}");
    }
}
