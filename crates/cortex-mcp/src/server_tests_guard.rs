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

// split compact dependencies output into (depends on, used by) path sets
fn compact_deps(out: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut dep, mut used) = (BTreeSet::new(), BTreeSet::new());
    let mut in_deps = true;
    for l in out.lines().map(str::trim) {
        match l {
            "depends on:" => in_deps = true,
            "used by:" => in_deps = false,
            "none" | "" => {}
            p if in_deps => {
                dep.insert(p.to_string());
            }
            p => {
                used.insert(p.to_string());
            }
        }
    }
    (dep, used)
}

// json lists hold absolute paths; make them relative
fn json_deps(out: &str, root: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let v: Value = serde_json::from_str(out).unwrap();
    let list = |k: &str| -> BTreeSet<String> {
        v[k].as_array()
            .unwrap_or_else(|| panic!("missing {k} in {out}"))
            .iter()
            .map(|p| rel(p.as_str().unwrap(), root))
            .collect()
    };
    (list("depends_on"), list("depended_by"))
}

#[test]
fn compact_dependencies_keep_every_json_path() {
    let root = root();
    let mut server = loaded(&root);
    let mut all_compact = BTreeSet::new();
    let mut all_json = BTreeSet::new();
    // util.rs is used by a, b, c; a.rs depends on util.rs
    for file in ["src/util.rs", "src/a.rs"] {
        let args = json!({ "path": format!("{root}/{file}") });
        let c_out = run(&mut server, "dependencies", args.clone(), "compact");
        let j_out = run(&mut server, "dependencies", args, "json");
        let (c_dep, c_used) = compact_deps(&c_out);
        let (j_dep, j_used) = json_deps(&j_out, &root);
        assert_eq!(c_dep, j_dep, "depends on differs for {file}: {c_out}");
        assert_eq!(c_used, j_used, "used by differs for {file}: {c_out}");
        all_compact.extend(c_dep.into_iter().chain(c_used));
        all_json.extend(j_dep.into_iter().chain(j_used));
    }
    assert!(!all_json.is_empty(), "no json paths");
    assert!(!all_compact.is_empty(), "no compact paths");
    assert_eq!(all_compact, all_json);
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
