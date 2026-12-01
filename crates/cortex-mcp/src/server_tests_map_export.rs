// tests for the map_export tool: MAP.json (compact code graph) next to CODEMAP.md,
// its compact/json returns, argument errors, determinism and cache reuse.
use super::*;
use cortex_agent::{Agent, CodeGraph, EdgeKind};

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-mapexp-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn old_time() -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)
}

fn plant_old_mtime(file: &std::path::Path) {
    let f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    f.set_modified(old_time()).unwrap();
}

fn mtime(file: &std::path::Path) -> std::time::SystemTime {
    std::fs::metadata(file).unwrap().modified().unwrap()
}

// calls, an import, a method call on an unknown receiver (possible edge),
// and a subdirectory (lib/) for the root filter
fn fixture(tag: &str) -> std::path::PathBuf {
    let root = scratch(&format!("{tag}-root"));
    put(
        &root,
        "lib/store.py",
        "class Store:\n    def save(self):\n        return 1\n\ndef helper():\n    return 1\n",
    );
    put(
        &root,
        "app.py",
        "from lib.store import Store\n\ndef run(thing):\n    helper()\n    thing.save()\n\ndef helper():\n    return 2\n",
    );
    root
}

fn loaded(tag: &str) -> (Server, std::path::PathBuf, std::path::PathBuf) {
    let root = fixture(tag);
    let cache = scratch(&format!("{tag}-cache"));
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    (server, root, cache)
}

// the trusted graph: a scratch agent over the same dir on disk
fn graph(root: &std::path::Path, sub: Option<&str>) -> CodeGraph {
    let r = root.to_str().unwrap();
    let mut agent = Agent::new();
    agent.load_project(r);
    match sub {
        None => agent.code_graph(None),
        Some(s) => agent.code_graph(Some(&format!("{r}/{s}"))),
    }
}

fn expected_file(g: &CodeGraph, root_json: &str) -> String {
    format!(
        "{{\"version\":1,\"cortex\":\"{}\",\"root\":{},\"counts\":{},\"nodes\":{},\"edges\":{},\"ambiguous\":{}}}",
        env!("CARGO_PKG_VERSION"),
        root_json,
        serde_json::to_string(&g.counts()).unwrap(),
        serde_json::to_string(&g.nodes).unwrap(),
        serde_json::to_string(&g.edges).unwrap(),
        serde_json::to_string(&g.ambiguous).unwrap(),
    )
}

fn summary(g: &CodeGraph) -> String {
    let c = g.counts();
    let kinds: Vec<String> = ["calls", "contains", "imports", "inherits", "references"]
        .iter()
        .map(|k| format!("{k} {}", c.by_kind[*k]))
        .collect();
    format!(
        "{} nodes, {} edges | by kind: {} | by confidence: exact {}, possible {} | ambiguous uses {}",
        c.nodes,
        c.edges,
        kinds.join(", "),
        c.by_confidence["exact"],
        c.by_confidence["possible"],
        c.ambiguous_uses
    )
}

// what a call with no arguments exports: possible edges are off by default
fn default_graph(root: &std::path::Path) -> CodeGraph {
    graph(root, None).filtered(false, None)
}

// 4 candidates for `ping` (ambiguous), 2 for `pong` (possible edges, opt-in)
fn ambiguous_fixture(tag: &str) -> std::path::PathBuf {
    let root = scratch(&format!("{tag}-root"));
    for i in 1..=4 {
        put(
            &root,
            &format!("p{i}.py"),
            &format!("class P{i}:\n    def ping(self):\n        return {i}\n"),
        );
    }
    for i in 1..=2 {
        put(
            &root,
            &format!("q{i}.py"),
            &format!("class Q{i}:\n    def pong(self):\n        return {i}\n"),
        );
    }
    put(
        &root,
        "app.py",
        "def run(thing):\n    thing.ping()\n    thing.pong()\n",
    );
    root
}

fn loaded_ambiguous(tag: &str) -> (Server, std::path::PathBuf, std::path::PathBuf) {
    let root = ambiguous_fixture(tag);
    let cache = scratch(&format!("{tag}-cache"));
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    (server, root, cache)
}

#[test]
fn map_export_fixture_has_the_edge_shapes_the_tests_rely_on() {
    let g = graph(&fixture("shape"), None);
    for k in [EdgeKind::Calls, EdgeKind::Contains] {
        assert!(g.edges.iter().any(|e| e.kind == k), "no {k:?} edge");
    }
    assert!(g.edges.iter().any(|e| e.confidence.as_str() == "possible"));
    let sub = graph(&fixture("shape2"), Some("lib"));
    assert!(sub.nodes.len() < g.nodes.len());
}

#[test]
fn map_export_requires_a_loaded_project() {
    let cache = scratch("noproj-cache");
    let mut server = Server::new().with_cache_dir(cache.clone());
    let err = server.dispatch("map_export", &json!({})).unwrap_err();
    assert_eq!(err, "no project loaded");
    assert!(!cache.join("MAP.json").exists());
}

#[test]
fn map_export_writes_the_whole_graph_with_exact_key_order() {
    let (mut server, root, cache) = loaded("full");
    let out = server.dispatch("map_export", &json!({})).unwrap();
    let g = default_graph(&root);

    let file = cache.join("MAP.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim_end_matches('\n'), expected_file(&g, "null"));
    assert!(!text.trim_end_matches('\n').contains('\n'), "not one line");
    assert_eq!(
        out,
        format!("{}\n{}", file.display(), summary(&g)),
        "compact return"
    );
}

#[test]
fn map_export_applies_include_possible_and_kinds() {
    let (mut server, root, cache) = loaded("filt");
    let out = server
        .dispatch(
            "map_export",
            &json!({ "include_possible": false, "kinds": ["calls", "contains"] }),
        )
        .unwrap();
    let g = graph(&root, None).filtered(false, Some(&[EdgeKind::Calls, EdgeKind::Contains]));
    assert!(!g.edges.is_empty());
    let text = std::fs::read_to_string(cache.join("MAP.json")).unwrap();
    assert_eq!(text.trim_end_matches('\n'), expected_file(&g, "null"));
    assert_eq!(out.lines().nth(1).unwrap(), summary(&g));
}

#[test]
fn map_export_root_filters_relative_and_absolute_alike() {
    let (mut server, root, cache) = loaded("root");
    let g = graph(&root, Some("lib"));
    let full = graph(&root, None);
    assert!(g.nodes.len() < full.nodes.len());

    server
        .dispatch("map_export", &json!({ "root": "lib" }))
        .unwrap();
    let text = std::fs::read_to_string(cache.join("MAP.json")).unwrap();
    assert_eq!(text.trim_end_matches('\n'), expected_file(&g, "\"lib\""));

    let abs = format!("{}/lib", root.to_str().unwrap());
    server
        .dispatch("map_export", &json!({ "root": abs }))
        .unwrap();
    let text = std::fs::read_to_string(cache.join("MAP.json")).unwrap();
    let root_json = serde_json::to_string(&abs).unwrap();
    assert_eq!(text.trim_end_matches('\n'), expected_file(&g, &root_json));
}

#[test]
fn map_export_json_format_returns_header_only() {
    let (mut server, root, cache) = loaded("json");
    let out = server
        .dispatch("map_export", &json!({ "format": "json" }))
        .unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    let g = default_graph(&root);
    let obj = v.as_object().unwrap();
    let mut keys: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
    keys.sort();
    assert_eq!(keys, vec!["cortex", "counts", "path", "root", "version"]);
    assert_eq!(
        v["path"],
        json!(cache.join("MAP.json").display().to_string())
    );
    assert_eq!(v["version"], json!(1));
    assert_eq!(v["cortex"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(v["root"], Value::Null);
    assert_eq!(v["counts"], serde_json::to_value(g.counts()).unwrap());
}

#[test]
fn map_export_rejects_bad_arguments_naming_them() {
    let (mut server, _root, cache) = loaded("errs");
    let err = server
        .dispatch("map_export", &json!({ "kinds": ["calls", "bogus"] }))
        .unwrap_err();
    assert!(err.contains("bogus"), "{err}");
    assert!(
        err.contains("calls, contains, imports, inherits, references"),
        "{err}"
    );
    for (args, name) in [
        (json!({ "kinds": "calls" }), "kinds"),
        (json!({ "kinds": [1] }), "kinds"),
        (json!({ "include_possible": "no" }), "include_possible"),
        (json!({ "root": 5 }), "root"),
    ] {
        let err = server.dispatch("map_export", &args).unwrap_err();
        assert!(err.contains(name), "{args}: {err}");
        assert_eq!(err, err.to_lowercase(), "{args}: {err}");
    }
    assert!(server
        .dispatch("map_export", &json!({ "format": "xml" }))
        .is_err());
    assert!(!cache.join("MAP.json").exists());
}

#[test]
fn map_export_is_byte_identical_across_runs_servers_and_cache_dirs() {
    let (mut a, root, cache_a) = loaded("det-a");
    a.dispatch("map_export", &json!({})).unwrap();
    let first = std::fs::read(cache_a.join("MAP.json")).unwrap();
    std::fs::remove_file(cache_a.join("MAP.json")).unwrap();
    a.dispatch("map_export", &json!({})).unwrap();
    assert_eq!(std::fs::read(cache_a.join("MAP.json")).unwrap(), first);

    let cache_b = scratch("det-b-cache");
    let mut b = Server::new().with_cache_dir(cache_b.clone());
    b.dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    b.dispatch("map_export", &json!({})).unwrap();
    assert_eq!(std::fs::read(cache_b.join("MAP.json")).unwrap(), first);
}

#[test]
fn map_export_unchanged_call_does_not_rewrite() {
    let (mut server, _root, cache) = loaded("same");
    let first = server.dispatch("map_export", &json!({})).unwrap();
    let file = cache.join("MAP.json");
    let before = std::fs::read(&file).unwrap();
    plant_old_mtime(&file);

    let second = server.dispatch("map_export", &json!({})).unwrap();

    assert_eq!(second, first);
    assert_eq!(mtime(&file), old_time(), "MAP.json was rewritten");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn map_export_changed_args_rewrite() {
    let (mut server, _root, cache) = loaded("args");
    server.dispatch("map_export", &json!({})).unwrap();
    let file = cache.join("MAP.json");
    plant_old_mtime(&file);

    server
        .dispatch("map_export", &json!({ "include_possible": true }))
        .unwrap();

    assert_ne!(mtime(&file), old_time(), "changed args reused MAP.json");
}

#[test]
fn map_export_changed_project_rewrites() {
    let (mut server, root, cache) = loaded("chg");
    server.dispatch("map_export", &json!({})).unwrap();
    let file = cache.join("MAP.json");
    plant_old_mtime(&file);
    put(&root, "extra.py", "def brand_new_thing():\n    return 2\n");

    server.dispatch("map_export", &json!({})).unwrap();

    assert_ne!(mtime(&file), old_time(), "stale MAP.json looked fresh");
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("brand_new_thing"));
}

#[test]
fn map_export_deleted_file_is_regenerated() {
    let (mut server, _root, cache) = loaded("del");
    server.dispatch("map_export", &json!({})).unwrap();
    let file = cache.join("MAP.json");
    let before = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();

    server.dispatch("map_export", &json!({})).unwrap();

    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn map_export_and_codemap_work_independently_and_codemap_keeps_map_stale() {
    let (mut server, root, cache) = loaded("indep");
    server.dispatch("map_export", &json!({})).unwrap();
    server.dispatch("codemap", &json!({})).unwrap();
    assert!(cache.join("CODEMAP.md").exists());
    assert!(cache.join("MAP.json").exists());

    // codemap in between refreshes its own manifest; MAP.json must still
    // notice the project changed
    put(&root, "extra.py", "def brand_new_thing():\n    return 2\n");
    server.dispatch("codemap", &json!({})).unwrap();
    let file = cache.join("MAP.json");
    plant_old_mtime(&file);
    server.dispatch("map_export", &json!({})).unwrap();
    assert_ne!(
        mtime(&file),
        old_time(),
        "codemap made stale MAP.json look fresh"
    );
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("brand_new_thing"));
}

#[test]
fn map_export_is_listed_in_tool_schemas() {
    let tools = crate::schema::tool_schemas();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "map_export")
        .expect("map_export missing from tool_schemas");
    let desc = tool["description"].as_str().unwrap();
    for word in ["MAP.json", "nodes", "edges"] {
        assert!(desc.contains(word), "description lacks {word}: {desc}");
    }
    let schema = &tool["inputSchema"];
    let props = schema["properties"].as_object().unwrap();
    for p in ["root", "include_possible", "kinds", "format"] {
        assert!(props.contains_key(p), "missing property {p}");
    }
    assert!(schema["required"].as_array().is_none_or(|r| r.is_empty()));
    assert_eq!(tools.len(), 30);
}

#[test]
fn map_export_omits_possible_edges_by_default() {
    let (mut server, _root, cache) = loaded("defpos");
    server.dispatch("map_export", &json!({})).unwrap();
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(cache.join("MAP.json")).unwrap()).unwrap();
    let edges = v["edges"].as_array().unwrap();
    assert!(!edges.is_empty());
    assert!(edges.iter().all(|e| e["confidence"] == "exact"));
}

#[test]
fn map_export_include_possible_true_brings_back_the_possible_edges() {
    let (mut server, root, cache) = loaded_ambiguous("incpos");
    server
        .dispatch("map_export", &json!({ "include_possible": true }))
        .unwrap();
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(cache.join("MAP.json")).unwrap()).unwrap();
    let possible: Vec<&Value> = v["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["confidence"] == "possible")
        .collect();
    assert_eq!(possible.len(), 2, "pong has 2 candidates: {possible:?}");
    assert!(possible
        .iter()
        .all(|e| e["to"].as_str().unwrap().contains("#pong@")));
    let g = graph(&root, None);
    let text = std::fs::read_to_string(cache.join("MAP.json")).unwrap();
    assert_eq!(text.trim_end_matches('\n'), expected_file(&g, "null"));
}

#[test]
fn map_export_puts_ambiguous_right_after_edges_and_keeps_it_by_default() {
    let (mut server, root, cache) = loaded_ambiguous("ambkey");
    server.dispatch("map_export", &json!({})).unwrap();
    let text = std::fs::read_to_string(cache.join("MAP.json")).unwrap();
    let at = |k: &str| {
        text.find(&format!("\"{k}\":"))
            .unwrap_or_else(|| panic!("no {k}"))
    };
    let order = [
        "version",
        "cortex",
        "root",
        "counts",
        "nodes",
        "edges",
        "ambiguous",
    ];
    let positions: Vec<usize> = order.iter().map(|k| at(k)).collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{positions:?}");
    let v: Value = serde_json::from_str(&text).unwrap();
    let amb = v["ambiguous"].as_array().unwrap();
    assert_eq!(amb.len(), 1);
    assert_eq!(amb[0]["name"], "ping");
    assert_eq!(amb[0]["candidates"], 4);
    assert_eq!(amb[0]["path"], root.join("app.py").to_str().unwrap());
    assert_eq!(
        text.trim_end_matches('\n'),
        expected_file(&default_graph(&root), "null")
    );
}

#[test]
fn map_export_header_and_summary_report_ambiguous_uses() {
    let (mut server, root, _cache) = loaded_ambiguous("ambhdr");
    let compact = server.dispatch("map_export", &json!({})).unwrap();
    let g = default_graph(&root);
    assert_eq!(g.counts().ambiguous_uses, 1);
    assert!(
        compact
            .lines()
            .nth(1)
            .unwrap()
            .ends_with(" | ambiguous uses 1"),
        "{compact}"
    );
    assert_eq!(compact.lines().nth(1).unwrap(), summary(&g));
    let out = server
        .dispatch("map_export", &json!({ "format": "json" }))
        .unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["counts"]["ambiguous_uses"], 1);
}

#[test]
fn map_export_schema_says_include_possible_defaults_to_false() {
    let tools = crate::schema::tool_schemas();
    let tool = tools.iter().find(|t| t["name"] == "map_export").unwrap();
    let desc = tool["inputSchema"]["properties"]["include_possible"]["description"]
        .as_str()
        .unwrap();
    assert!(desc.contains("default false"), "{desc}");
}
