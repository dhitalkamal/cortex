// tests for the map_report tool: schema, MAP_REPORT.md next to CODEMAP.md,
// compact and json output, determinism, errors, and no change to other tools.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("cortex-mcp-mapreport-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// a rust main, a ts import cycle, a ts hub imported twice, an unused file
fn fixture(tag: &str) -> std::path::PathBuf {
    let root = scratch(tag);
    put(&root, "Cargo.toml", "[package]\nname = \"pk\"\n");
    put(&root, "src/main.rs", "fn main() {}\n");
    put(
        &root,
        "a.ts",
        "import { b } from \"./b\";\nexport const a = () => b();\n",
    );
    put(
        &root,
        "b.ts",
        "import { a } from \"./a\";\nexport const b = () => a();\n",
    );
    put(&root, "hub.ts", "export const v = 1;\n");
    put(
        &root,
        "h1.ts",
        "import { v } from \"./hub\";\nexport const h1 = v;\n",
    );
    put(
        &root,
        "h2.ts",
        "import { v } from \"./hub\";\nexport const h2 = v;\n",
    );
    put(&root, "lonely.ts", "export const lonely = 1;\n");
    root
}

fn loaded(root: &std::path::Path, cache: &std::path::Path) -> Server {
    let mut server = Server::new().with_cache_dir(cache.to_path_buf());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    server
}

fn call(server: &mut Server, args: Value) -> String {
    let res = server.dispatch("map_report", &args);
    assert!(res.is_ok(), "map_report failed: {res:?}");
    res.unwrap()
}

// counts from a fresh agent, the oracle for the summary
fn counts(root: &std::path::Path) -> [usize; 5] {
    let mut agent = cortex_agent::Agent::new();
    let r = root.to_str().unwrap();
    agent.load_project(r);
    let problems = agent.problems(None);
    let of = |k: &str| problems.iter().filter(|p| p.kind == k).count();
    [
        agent.entry_points(None).len(),
        problems.len(),
        agent.dead_code(None).len(),
        of("hot_spot"),
        of("cycle"),
    ]
}

#[test]
fn map_report_is_listed_with_an_optional_format_and_no_required_args() {
    let mut server = Server::new();
    let resp = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .unwrap();
    let tools = resp["result"]["tools"].as_array().unwrap();
    let t = tools
        .iter()
        .find(|t| t["name"] == "map_report")
        .expect("map_report not listed");
    assert_eq!(t["inputSchema"]["type"], "object");
    let f = &t["inputSchema"]["properties"]["format"];
    assert_eq!(f["enum"], json!(["compact", "json"]));
    let required = t["inputSchema"]["required"].as_array();
    assert!(required.is_none_or(|r| r.is_empty()), "{t}");
    let desc = t["description"].as_str().unwrap();
    assert!(desc.contains("MAP_REPORT.md"), "{desc}");
    assert!(desc.contains("format=\"json\""), "{desc}");
}

#[test]
fn map_report_annotations_match_codemap() {
    let tools = crate::schema::tool_schemas();
    let a = tools
        .iter()
        .find(|t| t["name"] == "map_report")
        .expect("map_report not listed")["annotations"]
        .clone();
    assert_eq!(a["readOnlyHint"], json!(false));
    assert_eq!(a["destructiveHint"], json!(false));
    assert_eq!(a["idempotentHint"], json!(true));
    assert_eq!(a["openWorldHint"], json!(false));
}

#[test]
fn map_report_writes_the_report_next_to_codemap() {
    let root = fixture("w-root");
    let cache = scratch("w-cache");
    let mut server = loaded(&root, &cache);
    server.dispatch("codemap", &json!({})).unwrap();
    call(&mut server, json!({}));
    assert!(cache.join("CODEMAP.md").exists());
    let text = std::fs::read_to_string(cache.join("MAP_REPORT.md")).unwrap();

    let mut agent = cortex_agent::Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert_eq!(text, agent.map_report(root.to_str().unwrap()));
    assert!(text.starts_with("# Map report\n"), "{text}");
    assert!(!text.contains(root.to_str().unwrap()), "{text}");
}

#[test]
fn map_report_compact_output_is_the_path_and_a_summary_line() {
    let root = fixture("c-root");
    let cache = scratch("c-cache");
    let mut server = loaded(&root, &cache);
    let out = call(&mut server, json!({}));
    let [e, p, d, h, c] = counts(&root);
    assert!(e >= 1 && p >= 1 && d >= 1 && h >= 1 && c >= 1);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert_eq!(lines[0], cache.join("MAP_REPORT.md").to_str().unwrap());
    assert_eq!(
        lines[1],
        format!("{e} entry points, {p} problems, {d} dead, {h} hot spots, {c} cycles")
    );
}

#[test]
fn map_report_json_output_has_path_and_summary() {
    let root = fixture("j-root");
    let cache = scratch("j-cache");
    let mut server = loaded(&root, &cache);
    let out = call(&mut server, json!({ "format": "json" }));
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    let [e, p, d, h, c] = counts(&root);
    assert_eq!(
        v,
        json!({
            "path": cache.join("MAP_REPORT.md").to_str().unwrap(),
            "summary": {
                "entry_points": e,
                "problems": p,
                "dead": d,
                "hot_spots": h,
                "cycles": c,
            }
        })
    );
    assert!(cache.join("MAP_REPORT.md").exists());
}

#[test]
fn map_report_rejects_an_unknown_format() {
    let root = fixture("f-root");
    let cache = scratch("f-cache");
    let mut server = loaded(&root, &cache);
    let err = server
        .dispatch("map_report", &json!({ "format": "xml" }))
        .unwrap_err();
    assert!(err.contains("compact") && err.contains("json"), "{err}");
}

#[test]
fn map_report_file_is_identical_across_servers_and_cache_dirs() {
    let root = fixture("d-root");
    let (c1, c2) = (scratch("d-cache1"), scratch("d-cache2"));
    call(&mut loaded(&root, &c1), json!({}));
    call(&mut loaded(&root, &c2), json!({}));
    let a = std::fs::read(c1.join("MAP_REPORT.md")).unwrap();
    let b = std::fs::read(c2.join("MAP_REPORT.md")).unwrap();
    assert!(!a.is_empty());
    assert_eq!(a, b);
}

#[test]
fn map_report_twice_gives_the_same_file() {
    let root = fixture("t-root");
    let cache = scratch("t-cache");
    let mut server = loaded(&root, &cache);
    let first = call(&mut server, json!({}));
    let a = std::fs::read(cache.join("MAP_REPORT.md")).unwrap();
    assert!(!a.is_empty());
    assert_eq!(first, call(&mut server, json!({})));
    assert_eq!(a, std::fs::read(cache.join("MAP_REPORT.md")).unwrap());
}

#[test]
fn map_report_without_project_errors_and_writes_nothing() {
    let cache = scratch("np-cache");
    let mut server = Server::new().with_cache_dir(cache.clone());
    for args in [json!({}), json!({ "format": "json" })] {
        let err = server.dispatch("map_report", &args).unwrap_err();
        assert_eq!(err, "no project loaded");
    }
    assert!(!cache.join("MAP_REPORT.md").exists());
}

const PREVIOUS_TOOLS: [&str; 22] = [
    "open_file",
    "codemap",
    "load_project",
    "outline",
    "overview",
    "context",
    "find_usages",
    "callers",
    "callees",
    "methods",
    "subtypes",
    "supertypes",
    "goto_definition",
    "rename",
    "dependencies",
    "diagnostics",
    "quick_fixes",
    "apply_quick_fix",
    "extract",
    "inline",
    "save",
    "source",
];

#[test]
fn the_other_tool_names_are_unchanged() {
    let names: Vec<String> = crate::schema::tool_schemas()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(names.contains(&"map_report".to_string()), "{names:?}");
    let rest: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|n| {
            ![
                "map_report",
                "map_export",
                "map_page",
                "flow",
                "explain",
                "path",
                "affected",
                "http_links",
            ]
            .contains(n)
        })
        .collect();
    assert_eq!(rest, PREVIOUS_TOOLS.to_vec());
}

#[test]
fn map_report_leaves_codemap_and_the_live_agent_untouched() {
    let root = fixture("r-root");
    let cache = scratch("r-cache");
    let mut server = loaded(&root, &cache);
    let map_before = server.dispatch("codemap", &json!({})).unwrap();
    let file_before = std::fs::read(cache.join("CODEMAP.md")).unwrap();
    let outline_before = server.dispatch("outline", &json!({})).unwrap();
    let overview_before = server.dispatch("overview", &json!({})).unwrap();

    call(&mut server, json!({}));

    assert_eq!(map_before, server.dispatch("codemap", &json!({})).unwrap());
    assert_eq!(
        file_before,
        std::fs::read(cache.join("CODEMAP.md")).unwrap()
    );
    assert_eq!(
        outline_before,
        server.dispatch("outline", &json!({})).unwrap()
    );
    assert_eq!(
        overview_before,
        server.dispatch("overview", &json!({})).unwrap()
    );
}
