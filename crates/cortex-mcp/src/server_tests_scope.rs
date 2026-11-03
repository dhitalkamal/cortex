// tests for the optional `path` prefix filter and `limit` line cap on
// overview, outline and diagnostics (compact output; json honours path only).
use super::*;

const TOOLS: [&str; 3] = ["overview", "outline", "diagnostics"];
const MORE: &str = "more lines, narrow with path=...";

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-scope-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// one def and one unresolved call per file, so every tool emits one line per file
pub(super) fn body(name: &str) -> String {
    format!("fn def_{name}() {{ missing_{name}(); }}\n")
}

// returns (server, root string); the cache dir is injected, never the home cache
pub(super) fn load(tag: &str, files: &[(String, String)]) -> (Server, String) {
    let root = scratch(&format!("{tag}-root"));
    for (rel, text) in files {
        put(&root, rel, text);
    }
    let cache = scratch(&format!("{tag}-cache"));
    let root_str = root.to_str().unwrap().to_string();
    let mut server = Server::new().with_cache_dir(cache);
    server
        .dispatch("load_project", &json!({ "root": root_str }))
        .unwrap();
    (server, root_str)
}

// small project: src/a, src/abc, src/app/x, lib/l
fn small(tag: &str) -> (Server, String) {
    let files: Vec<(String, String)> = [
        ("src/a.rs", "a"),
        ("src/abc.rs", "abc"),
        ("src/app/x.rs", "x"),
        ("lib/l.rs", "l"),
    ]
    .iter()
    .map(|(p, n)| (p.to_string(), body(n)))
    .collect();
    load(tag, &files)
}

// 250 files in 5 dirs of 50: each tool yields 250 file/def/diag lines
fn big(tag: &str) -> (Server, String) {
    let files: Vec<(String, String)> = (0..250)
        .map(|i| (format!("src/g{}/f{i}.rs", i / 50), body(&format!("n{i}"))))
        .collect();
    load(tag, &files)
}

pub(super) fn run(server: &mut Server, tool: &str, args: Value) -> Result<String, String> {
    server.dispatch(tool, &args)
}

// lines of a compact result that belong to the file-scoped part (no problems line)
fn file_lines(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| !l.starts_with("problems: "))
        .map(str::to_string)
        .collect()
}

// lines a tool emits per file (diagnostics may report more than one per file)
fn per_file(server: &mut Server, tool: &str, files: usize) -> usize {
    let all = file_lines(&run(server, tool, json!({ "limit": 100000 })).unwrap());
    assert_eq!(all.len() % files, 0, "{tool}: {all:?}");
    assert!(!all.is_empty(), "{tool}");
    all.len() / files
}

#[test]
fn path_prefix_keeps_only_that_directory() {
    let (mut server, _) = small("dir");
    for tool in TOOLS {
        let per = per_file(&mut server, tool, 4);
        let all = file_lines(&run(&mut server, tool, json!({})).unwrap());
        assert_eq!(all.len(), 4 * per, "{tool}: {all:?}");
        let got = run(&mut server, tool, json!({ "path": "src/app" })).unwrap();
        assert_eq!(got.lines().count(), per, "{tool}: {got}");
        assert!(got.starts_with("src/app/x.rs"), "{tool}: {got}");
        let src = run(&mut server, tool, json!({ "path": "src/" })).unwrap();
        let want: Vec<String> = all
            .iter()
            .filter(|l| l.starts_with("src/"))
            .cloned()
            .collect();
        assert_eq!(want.len(), 3 * per, "{tool}");
        assert_eq!(file_lines(&src), want, "{tool}");
    }
}

#[test]
fn path_is_a_plain_string_prefix() {
    let (mut server, _) = small("plain");
    for tool in TOOLS {
        let per = per_file(&mut server, tool, 4);
        let got = run(&mut server, tool, json!({ "path": "src/a" })).unwrap();
        let lines = file_lines(&got);
        // src/a.rs, src/abc.rs and src/app/x.rs all start with "src/a"
        assert_eq!(lines.len(), 3 * per, "{tool}: {got}");
        assert!(
            lines.iter().all(|l| l.starts_with("src/a")),
            "{tool}: {got}"
        );
        let abc = run(&mut server, tool, json!({ "path": "src/ab" })).unwrap();
        assert_eq!(abc.lines().count(), per, "{tool}: {abc}");
        assert!(abc.starts_with("src/abc.rs"), "{tool}: {abc}");
    }
}

#[test]
fn absolute_path_under_root_equals_relative() {
    let (mut server, root) = small("abs");
    for tool in TOOLS {
        let rel = run(&mut server, tool, json!({ "path": "src/app" })).unwrap();
        let abs = run(
            &mut server,
            tool,
            json!({ "path": format!("{root}/src/app") }),
        )
        .unwrap();
        assert_eq!(abs, rel, "{tool}");
        assert!(
            !rel.is_empty(),
            "{tool}: relative filter must match something"
        );
    }
}

#[test]
fn empty_path_means_no_filter() {
    let (mut server, _) = small("empty");
    for tool in TOOLS {
        let all = run(&mut server, tool, json!({})).unwrap();
        let empty = run(&mut server, tool, json!({ "path": "" })).unwrap();
        assert_eq!(empty, all, "{tool}");
    }
}

#[test]
fn non_string_path_is_an_error() {
    let (mut server, _) = small("badpath");
    for tool in TOOLS {
        for bad in [json!(5), json!(true), json!(["src"])] {
            let err = run(&mut server, tool, json!({ "path": bad })).unwrap_err();
            assert_eq!(err, "path must be a string", "{tool} {bad}");
        }
    }
}

#[test]
fn path_matching_nothing_is_empty_not_an_error_or_truncation() {
    let (mut server, _) = small("none");
    for tool in TOOLS {
        let out = run(&mut server, tool, json!({ "path": "nope/" })).unwrap();
        assert_eq!(out, "", "{tool}");
        let out = run(&mut server, tool, json!({ "path": "nope/", "limit": 1 })).unwrap();
        assert_eq!(out, "", "{tool} with limit");
    }
}

#[test]
fn filtered_overview_has_no_problems_line_unfiltered_has() {
    let (mut server, _) = small("problems");
    let all = run(&mut server, "overview", json!({})).unwrap();
    assert!(
        all.lines().last().unwrap().starts_with("problems: "),
        "{all}"
    );
    let some = run(&mut server, "overview", json!({ "path": "lib/" })).unwrap();
    assert!(!some.contains("problems:"), "{some}");
    assert_eq!(some.lines().count(), 1, "{some}");
    assert!(some.starts_with("lib/l.rs"), "{some}");
}

#[test]
fn invalid_limit_is_an_error() {
    let (mut server, _) = small("badlimit");
    for tool in TOOLS {
        for bad in [json!(0), json!(-1), json!(1.5), json!("5"), json!(true)] {
            let err = run(&mut server, tool, json!({ "limit": bad })).unwrap_err();
            assert_eq!(err, "limit must be a positive integer", "{tool} {bad}");
        }
    }
}

#[test]
fn limit_keeps_first_lines_in_order_and_reports_dropped_count() {
    let (mut server, _) = small("limit");
    for tool in TOOLS {
        let all: Vec<String> = run(&mut server, tool, json!({}))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let out = run(&mut server, tool, json!({ "limit": 2 })).unwrap();
        let got: Vec<&str> = out.lines().collect();
        let dropped = all.len() - 2;
        assert_eq!(got.len(), 3, "{tool}: {out}");
        assert_eq!(&got[..2], &[all[0].as_str(), all[1].as_str()], "{tool}");
        assert_eq!(got[2], format!("{dropped} {MORE}"), "{tool}");
    }
}

#[test]
fn limit_of_one_drops_the_rest_with_exact_count() {
    let (mut server, _) = small("limit1");
    let out = run(&mut server, "outline", json!({ "limit": 1 })).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert_eq!(lines[1], "3 more lines, narrow with path=...");
}

#[test]
fn exactly_limit_lines_is_not_truncated() {
    let (mut server, _) = small("exact");
    for tool in ["outline", "diagnostics"] {
        let all = run(&mut server, tool, json!({})).unwrap();
        let n = all.lines().count();
        assert!(n >= 4, "{tool}");
        for limit in [n, n + 1, 1000] {
            let out = run(&mut server, tool, json!({ "limit": limit })).unwrap();
            assert_eq!(out, all, "{tool} limit {limit}");
        }
    }
    // overview is 4 file lines plus the problems line
    let all = run(&mut server, "overview", json!({})).unwrap();
    assert_eq!(all.lines().count(), 5);
    let out = run(&mut server, "overview", json!({ "limit": 5 })).unwrap();
    assert_eq!(out, all);
}

#[test]
fn path_and_limit_combine_filter_first() {
    let (mut server, _) = small("combo");
    for tool in TOOLS {
        let per = per_file(&mut server, tool, 4);
        let out = run(&mut server, tool, json!({ "path": "src/a", "limit": 1 })).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{tool}: {out}");
        assert!(lines[0].starts_with("src/a"), "{tool}: {out}");
        // 3 files match, 1 line kept
        let dropped = 3 * per - 1;
        assert_eq!(lines[1], format!("{dropped} {MORE}"), "{tool}");
    }
}

#[test]
fn default_limit_truncates_a_big_project_with_the_right_count() {
    let (mut server, _) = big("default");
    for tool in TOOLS {
        let full = run(&mut server, tool, json!({ "limit": 100000 })).unwrap();
        let total = full.lines().count();
        assert!(total >= 250, "{tool}: fixture too small ({total})");
        assert!(
            !full.contains(MORE),
            "{tool}: explicit large limit must show all"
        );

        let out = run(&mut server, tool, json!({})).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 201, "{tool}");
        let full_lines: Vec<&str> = full.lines().collect();
        assert_eq!(
            &lines[..200],
            &full_lines[..200],
            "{tool}: order must be kept"
        );
        assert_eq!(lines[200], format!("{} {MORE}", total - 200), "{tool}");
    }
}

#[test]
fn narrowing_a_big_project_by_path_fits_under_the_default() {
    let (mut server, _) = big("narrow");
    for tool in TOOLS {
        let per = per_file(&mut server, tool, 250);
        let out = run(&mut server, tool, json!({ "path": "src/g2/" })).unwrap();
        assert_eq!(out.lines().count(), 50 * per, "{tool}");
        assert!(out.lines().all(|l| l.starts_with("src/g2/")), "{tool}");
    }
}

#[test]
fn json_ignores_limit_but_honours_path() {
    let (mut server, _) = small("json");
    for tool in ["outline", "diagnostics"] {
        let per = per_file(&mut server, tool, 4);
        let full: Value =
            serde_json::from_str(&run(&mut server, tool, json!({ "format": "json" })).unwrap())
                .unwrap();
        assert_eq!(full.as_array().unwrap().len(), 4 * per, "{tool}");
        let limited = run(&mut server, tool, json!({ "format": "json", "limit": 1 })).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&limited).unwrap(),
            full,
            "{tool}"
        );
        assert!(!limited.contains(MORE), "{tool}");

        let args = json!({ "format": "json", "path": "src/app" });
        let scoped = run(&mut server, tool, args).unwrap();
        let v: Value = serde_json::from_str(&scoped).unwrap();
        assert_eq!(v.as_array().unwrap().len(), per, "{tool}: {scoped}");
        assert!(scoped.contains("src/app/x.rs"), "{tool}");
        assert!(!scoped.contains("lib/l.rs"), "{tool}");
    }
    let args = json!({ "format": "json", "path": "lib/" });
    let scoped = run(&mut server, "overview", args).unwrap();
    assert!(scoped.contains("lib/l.rs"), "{scoped}");
    assert!(!scoped.contains("src/a.rs"), "{scoped}");
    let args = json!({ "format": "json", "limit": 1 });
    let full = run(&mut server, "overview", args).unwrap();
    assert!(
        full.contains("src/abc.rs") && full.contains("lib/l.rs"),
        "{full}"
    );
}

#[test]
fn schemas_document_path_and_limit_as_optional() {
    let tools = crate::schema::tool_schemas();
    for name in TOOLS {
        let t = tools.iter().find(|t| t["name"] == name).unwrap();
        let props = &t["inputSchema"]["properties"];
        assert_eq!(props["path"]["type"], "string", "{name}");
        assert_eq!(props["limit"]["type"], "integer", "{name}");
        let req = t["inputSchema"]
            .get("required")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(!req.iter().any(|r| r == "path" || r == "limit"), "{name}");
        let note = props["limit"]["description"].as_str().unwrap_or("");
        assert!(
            note.contains("json"),
            "{name}: limit must say json ignores it"
        );
    }
}

// small project plus a sibling src/apple so "src/app" and "src/app/" differ
fn with_sibling(tag: &str) -> (Server, String) {
    let files: Vec<(String, String)> = [
        ("src/app/x.rs", "x"),
        ("src/apple/y.rs", "y"),
        ("lib/l.rs", "l"),
    ]
    .iter()
    .map(|(p, n)| (p.to_string(), body(n)))
    .collect();
    load(tag, &files)
}

#[test]
fn dot_and_dotdot_segments_in_path_are_folded() {
    let (mut server, _) = small("fold");
    for tool in TOOLS {
        let plain = run(&mut server, tool, json!({ "path": "src/app" })).unwrap();
        assert!(!plain.is_empty(), "{tool}: plain filter must match");
        for p in ["./src/app", "src/./app", "src/../src/app", "./src/./app"] {
            let got = run(&mut server, tool, json!({ "path": p })).unwrap();
            assert_eq!(got, plain, "{tool} {p}");
        }
        let slash = run(&mut server, tool, json!({ "path": "src/app/" })).unwrap();
        assert!(!slash.is_empty(), "{tool}: slash filter must match");
        for p in ["./src/app/", "src/./app/", "src/../src/app/"] {
            let got = run(&mut server, tool, json!({ "path": p })).unwrap();
            assert_eq!(got, slash, "{tool} {p}");
        }
    }
}

#[test]
fn trailing_slash_stays_a_prefix_distinction_after_folding() {
    let (mut server, _) = with_sibling("slash");
    for tool in TOOLS {
        let bare = run(&mut server, tool, json!({ "path": "src/app" })).unwrap();
        let slash = run(&mut server, tool, json!({ "path": "src/app/" })).unwrap();
        assert!(bare.contains("src/apple/y.rs"), "{tool}: {bare}");
        assert!(bare.contains("src/app/x.rs"), "{tool}: {bare}");
        assert!(slash.contains("src/app/x.rs"), "{tool}: {slash}");
        assert!(!slash.contains("src/apple"), "{tool}: {slash}");
        let dotted = run(&mut server, tool, json!({ "path": "./src/app/" })).unwrap();
        assert_eq!(dotted, slash, "{tool}");
        let dotted = run(&mut server, tool, json!({ "path": "./src/app" })).unwrap();
        assert_eq!(dotted, bare, "{tool}");
    }
}

#[test]
fn dot_means_the_whole_project() {
    let (mut server, _) = small("dot");
    for tool in TOOLS {
        let all = run(&mut server, tool, json!({})).unwrap();
        assert!(!all.is_empty(), "{tool}");
        for p in [".", "./", "././", "src/.."] {
            let got = run(&mut server, tool, json!({ "path": p })).unwrap();
            assert_eq!(got, all, "{tool} {p}");
        }
        let empty = run(&mut server, tool, json!({ "path": "" })).unwrap();
        assert_eq!(empty, all, "{tool}");
    }
}

#[test]
fn path_escaping_the_root_is_an_empty_scope() {
    let (mut server, _) = small("escape");
    for tool in TOOLS {
        let all = run(&mut server, tool, json!({})).unwrap();
        assert!(!all.is_empty(), "{tool}");
        for p in ["../x", "src/../../x", "../src/app", ".."] {
            let out = run(&mut server, tool, json!({ "path": p })).unwrap();
            assert_eq!(out, "", "{tool} {p}");
        }
    }
}

#[test]
fn path_escaping_the_root_is_empty_in_json_like_a_miss() {
    let (mut server, _) = small("escjson");
    for tool in TOOLS {
        let args = json!({ "format": "json", "path": "nope/" });
        let miss = run(&mut server, tool, args).unwrap();
        for p in ["../x", "src/../../x", "../src/app"] {
            let args = json!({ "format": "json", "path": p });
            let out = run(&mut server, tool, args).unwrap();
            assert_eq!(out, miss, "{tool} {p}");
        }
    }
}
