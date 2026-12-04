// tests for Agent::graph_html: self-contained offline page, no external urls,
// cluster nodes sized by file count, weighted cluster edges, embedded json.
//
// pinned json (script type="application/json" id="graph-data"):
// { "clusters": [ { "name": str, "x": num, "y": num,
//                   "files": [ { "path": root-relative str, "x": num, "y": num } ] } ],
//   "links": [ { "from": cluster name, "to": cluster name, "weight": int } ],
//   "file_links": [ { "from": path, "to": path, "weight": int } ] }
// "links" = undirected cluster pairs (from != to, one entry per pair) whose
// weight is the sum of file_links weights crossing the pair.
// svg: one `<circle` per cluster with data-cluster="<name>" and r="<num>" on
// the same tag; one `<line` per links entry with data-weight="<int>".
use std::collections::BTreeMap;

use cortex_agent::Agent;
use serde_json::Value;

const ROOT: &str = "/proj/src";

// group a has 4 files, group b has 2, one weak link b/q.rs -> a::x::hub
fn fixture() -> Vec<(String, String)> {
    let f = |p: &str, t: &str| (p.to_string(), t.to_string());
    vec![
        f("/proj/src/a/x.rs", "pub fn hub() -> i32 {\n    1\n}\n"),
        f(
            "/proj/src/a/y.rs",
            "use crate::a::x::hub;\npub fn y1() -> i32 {\n    hub() + hub()\n}\n",
        ),
        f(
            "/proj/src/a/z.rs",
            "use crate::a::x::hub;\nuse crate::a::y::y1;\npub fn z1() -> i32 {\n    hub() + hub() + y1()\n}\n",
        ),
        f(
            "/proj/src/a/w.rs",
            "use crate::a::x::hub;\nuse crate::a::z::z1;\npub fn w1() -> i32 {\n    hub() + z1() + hub()\n}\n",
        ),
        f("/proj/src/b/p.rs", "pub fn engine() -> i32 {\n    2\n}\n"),
        f(
            "/proj/src/b/q.rs",
            "use crate::a::x::hub;\nuse crate::b::p::engine;\npub fn q1() -> i32 {\n    engine() + engine() + hub()\n}\n",
        ),
    ]
}

fn agent_with(files: &[(String, String)]) -> Agent {
    let mut agent = Agent::new();
    for (p, t) in files {
        agent.open(p, t);
    }
    agent
}

fn html_of(files: &[(String, String)]) -> String {
    agent_with(files).graph_html(ROOT)
}

// parse the embedded json block
fn data_of(html: &str) -> Value {
    let marker = "id=\"graph-data\"";
    let at = html.find(marker).expect("graph-data block missing");
    let start = html[at..].find('>').unwrap() + at + 1;
    let end = html[start..].find("</script>").unwrap() + start;
    serde_json::from_str(&html[start..end]).expect("graph-data is valid json")
}

// the opening tag text of every element starting with `open` that has `attr`
fn tags<'a>(html: &'a str, open: &str, attr: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find(open) {
        let tail = &rest[i..];
        let end = tail.find('>').unwrap_or(tail.len());
        if tail[..end].contains(attr) {
            out.push(&tail[..end]);
        }
        rest = &tail[open.len()..];
    }
    out
}

// value of attr="..." inside one tag
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let s = tag.find(&key)? + key.len();
    let e = tag[s..].find('"')? + s;
    Some(&tag[s..e])
}

fn paths_of(data: &Value) -> Vec<String> {
    data["clusters"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| {
            c["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["path"].as_str().unwrap().to_string())
        })
        .collect()
}

#[test]
fn fixture_splits_into_four_and_two_files() {
    // guards the fixture itself: louvain must split it 4 + 2
    let cs = agent_with(&fixture()).clusters(ROOT);
    let mut sizes: Vec<usize> = cs.iter().map(|c| c.files.len()).collect();
    sizes.sort();
    assert_eq!(sizes, vec![2, 4]);
}

#[test]
fn page_is_self_contained_with_no_external_refs() {
    let html = html_of(&fixture());
    assert!(html.contains("<svg"), "inline svg missing");
    assert!(!html.contains("http"), "no url of any kind");
    assert!(!html.contains("src="), "no src attribute");
    assert!(!html.contains("href="), "no href attribute");
    assert!(html.contains("<input") && html.contains("id=\"search\""));
}

#[test]
fn one_cluster_circle_per_cluster_sized_by_file_count() {
    let agent = agent_with(&fixture());
    let html = agent.graph_html(ROOT);
    let circles = tags(&html, "<circle", "data-cluster");
    assert_eq!(circles.len(), 2);
    let radius_of = |name: &str| -> f64 {
        let t = circles
            .iter()
            .find(|t| attr(t, "data-cluster") == Some(name))
            .unwrap_or_else(|| panic!("no circle for {name}"));
        attr(t, "r")
            .expect("r attribute")
            .parse()
            .expect("numeric r")
    };
    let cs = agent.clusters(ROOT);
    let big = cs.iter().find(|c| c.files.len() == 4).unwrap();
    let small = cs.iter().find(|c| c.files.len() == 2).unwrap();
    assert!(radius_of(&big.name) > radius_of(&small.name));
}

#[test]
fn cluster_edges_are_weighted_lines_matching_json_links() {
    let html = html_of(&fixture());
    let data = data_of(&html);
    let links = data["links"].as_array().expect("links array");
    assert_eq!(links.len(), 1, "one undirected cross pair");
    let w = links[0]["weight"].as_u64().unwrap();
    assert!(w > 0);
    let lines = tags(&html, "<line", "data-weight");
    assert_eq!(lines.len(), 1);
    assert_eq!(
        attr(lines[0], "data-weight")
            .unwrap()
            .parse::<u64>()
            .unwrap(),
        w
    );
    // weight equals the sum of crossing file links
    let mut member: BTreeMap<String, String> = BTreeMap::new();
    for c in data["clusters"].as_array().unwrap() {
        for f in c["files"].as_array().unwrap() {
            member.insert(
                f["path"].as_str().unwrap().to_string(),
                c["name"].as_str().unwrap().to_string(),
            );
        }
    }
    let crossing: u64 = data["file_links"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| member[l["from"].as_str().unwrap()] != member[l["to"].as_str().unwrap()])
        .map(|l| l["weight"].as_u64().unwrap())
        .sum();
    assert_eq!(crossing, w);
}

#[test]
fn json_block_has_clusters_files_positions_and_file_links() {
    let html = html_of(&fixture());
    let data = data_of(&html);
    let clusters = data["clusters"].as_array().unwrap();
    assert_eq!(clusters.len(), 2);
    for c in clusters {
        assert!(c["name"].as_str().is_some());
        for f in c["files"].as_array().unwrap() {
            for k in ["x", "y"] {
                let v = f[k].as_f64().unwrap_or_else(|| panic!("file {k} missing"));
                assert!((0.0..=1000.0).contains(&v));
            }
        }
    }
    let mut paths = paths_of(&data);
    paths.sort();
    assert_eq!(
        paths,
        vec!["a/w.rs", "a/x.rs", "a/y.rs", "a/z.rs", "b/p.rs", "b/q.rs"]
    );
    let fl = data["file_links"].as_array().unwrap();
    assert!(fl.iter().any(|l| l["from"] == "b/q.rs"
        && l["to"] == "a/x.rs"
        && l["weight"].as_u64().unwrap() > 0));
}

#[test]
fn hostile_names_are_escaped_in_html_but_kept_in_json() {
    let mut files = fixture();
    let weird = "/proj/src/a<b>&\"'q.rs";
    let script_dir = "/proj/src/d</script>x/f.rs";
    files.push((
        weird.to_string(),
        "pub fn weird() -> i32 {\n    3\n}\n".to_string(),
    ));
    files.push((
        script_dir.to_string(),
        "pub fn sneaky() -> i32 {\n    4\n}\n".to_string(),
    ));
    let html = html_of(&files);
    assert!(!html.contains("a<b>"), "raw tag from file name");
    assert!(!html.contains("&\"'q"), "raw special run from file name");
    assert!(
        !html.contains("d</script>x"),
        "raw closing script from dir name"
    );
    assert_eq!(
        html.matches("</script>").count(),
        html.matches("<script").count()
    );
    let all = paths_of(&data_of(&html));
    assert!(all.contains(&"a<b>&\"'q.rs".to_string()));
    assert!(all.contains(&"d</script>x/f.rs".to_string()));
}

#[test]
fn graph_html_is_deterministic() {
    let a = html_of(&fixture());
    assert_eq!(a, html_of(&fixture()));
    let mut rev = fixture();
    rev.reverse();
    assert_eq!(a, html_of(&rev));
}
