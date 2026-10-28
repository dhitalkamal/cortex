// guard test: compact output must keep the same (path, line) hits as json.
use super::*;
use std::collections::BTreeSet;

type Hits = BTreeSet<(String, usize)>;

fn root() -> String {
    format!("{}/fixtures/guard", env!("CARGO_MANIFEST_DIR"))
}

fn loaded(root: &str) -> Server {
    let mut server = Server::new();
    server
        .dispatch("load_project", &json!({ "root": root }))
        .unwrap();
    server
}

// run one tool with the given format
fn run(server: &mut Server, tool: &str, mut args: Value, format: &str) -> String {
    args["format"] = json!(format);
    server.dispatch(tool, &args).unwrap()
}

// make a path relative to the load_project root
fn rel(path: &str, root: &str) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .trim_start_matches('/')
        .to_string()
}

// compact lines look like 'path:line:col: ...'; paths hold no ':' here
fn compact_hits(out: &str, root: &str) -> Hits {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split(':');
            let path = f.next()?;
            let line = f.next()?.trim().parse::<usize>().ok()?;
            f.next()?.trim().parse::<usize>().ok()?;
            Some((rel(path, root), line))
        })
        .collect()
}

// json entries are objects; loc picks the object holding path and line
fn json_hits(out: &str, root: &str, loc: impl Fn(&Value) -> &Value) -> Hits {
    let v: Value = serde_json::from_str(out).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let l = loc(e);
            (
                rel(l["path"].as_str().unwrap(), root),
                l["line"].as_u64().unwrap() as usize,
            )
        })
        .collect()
}

fn files(h: &Hits) -> BTreeSet<&String> {
    h.iter().map(|(p, _)| p).collect()
}

#[test]
fn compact_find_usages_keeps_every_json_hit() {
    let root = root();
    let mut server = loaded(&root);
    let args = json!({ "path": format!("{root}/src/util.rs"), "symbol": "helper" });
    let c_out = run(&mut server, "find_usages", args.clone(), "compact");
    let j_out = run(&mut server, "find_usages", args, "json");
    let compact = compact_hits(&c_out, &root);
    let json = json_hits(&j_out, &root, |e| e);
    assert!(!json.is_empty(), "no json hits");
    assert!(!compact.is_empty(), "no compact hits: {c_out}");
    assert!(
        files(&json).len() >= 3,
        "usages span too few files: {json:?}"
    );
    assert_eq!(compact, json);
}

#[test]
fn compact_diagnostics_keep_every_json_hit() {
    let root = root();
    let mut server = loaded(&root);
    let c_out = run(&mut server, "diagnostics", json!({}), "compact");
    let j_out = run(&mut server, "diagnostics", json!({}), "json");
    let compact = compact_hits(&c_out, &root);
    let json = json_hits(&j_out, &root, |e| &e["location"]);
    assert!(!json.is_empty(), "no json diagnostics");
    assert!(!compact.is_empty(), "no compact diagnostics: {c_out}");
    assert_eq!(compact, json);
}
