// tests for Agent::map_page_json: real analysis (graph, entry points, dead
// code, problems, clusters) mapped to the map page JSON contract.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;
use serde_json::{json, Value};

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mapdata-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn load(root: &Path) -> Agent {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent
}

fn page(root: &Path) -> Value {
    load(root).map_page_json(root.to_str().unwrap())
}

// an import cycle (a <-> b), a hot spot (core has 3 dependents), a main guard,
// an unused def, an orphan file and a name-only member call (possible edge)
fn fixture(root: &Path) {
    put(root, "core.py", "def used():\n    return 1\n");
    put(
        root,
        "app.py",
        "from core import used\nfrom a import fa\n\ndef unused():\n    return 0\n\ndef run():\n    return used() + fa()\n\nif __name__ == \"__main__\":\n    run()\n",
    );
    put(
        root,
        "a.py",
        "from b import fb\nfrom core import used\n\ndef fa():\n    return fb() + used()\n",
    );
    put(
        root,
        "b.py",
        "from a import fa\nfrom core import used\n\ndef fb():\n    return used()\n\ndef back():\n    return fa()\n",
    );
    put(
        root,
        "store.py",
        "class Store:\n    def save(self):\n        return 1\n",
    );
    put(root, "user.py", "def go(thing):\n    thing.save()\n");
    put(root, "orphan.py", "def stray():\n    pass\n");
}

fn rel<'a>(root: &str, abs: &'a str) -> Option<&'a str> {
    abs.strip_prefix(root.trim_end_matches('/'))?
        .strip_prefix('/')
}

fn sorted_unique(v: Vec<String>) -> Value {
    let set: BTreeSet<String> = v.into_iter().collect();
    json!(set.into_iter().collect::<Vec<_>>())
}

// the expected page, assembled by hand from the five analyses and the rules
fn expected(agent: &Agent, root: &str) -> Value {
    let g = agent.code_graph(Some(root));
    let file_id = |p: &str| {
        g.nodes
            .iter()
            .find(|n| n.kind == "file" && n.id == p)
            .map(|n| n.id.clone())
    };
    let def_id = |p: &str, name: &str, line: usize| {
        g.nodes
            .iter()
            .find(|n| n.kind != "file" && n.path == p && n.name == name && n.line == line)
            .map(|n| n.id.clone())
    };

    let mut entries = Vec::new();
    for e in agent.entry_points(Some(root)) {
        let Some(p) = rel(root, &e.path) else {
            continue;
        };
        if let Some(id) = def_id(p, &e.name, e.line).or_else(|| file_id(p)) {
            entries.push(id);
        }
    }

    let mut dead = Vec::new();
    for d in agent.dead_code(Some(root)) {
        let Some(p) = rel(root, &d.path) else {
            continue;
        };
        let id = if d.kind == "file" {
            file_id(p)
        } else {
            def_id(p, &d.name, d.line)
        };
        dead.extend(id);
    }

    // notes carry no machine paths: every "<root>/" is stripped
    let prefix = format!("{}/", root.trim_end_matches('/'));
    let mut problems = Vec::new();
    for p in agent.problems(Some(root)) {
        let note = p.message.replace(&prefix, "");
        let Some(path) = rel(root, &p.path) else {
            continue;
        };
        match p.kind {
            "cycle" => {
                let list = p.message.strip_prefix("import cycle: ").unwrap();
                let mut ids: Vec<String> = list
                    .split(" -> ")
                    .filter_map(|a| rel(root, a).and_then(file_id))
                    .collect();
                ids.pop();
                problems.push(json!({"kind": "cycle", "nodes": ids, "note": note}));
            }
            "hot_spot" | "oversized" => {
                if let Some(id) = file_id(path) {
                    problems.push(json!({"kind": p.kind, "nodes": [id], "note": note}));
                }
            }
            _ => {}
        }
    }

    let clusters: Vec<Value> = agent
        .clusters(root)
        .into_iter()
        .map(|c| json!({"name": c.name, "files": c.files}))
        .collect();

    json!({
        "nodes": serde_json::to_value(&g.nodes).unwrap(),
        "edges": serde_json::to_value(&g.edges).unwrap(),
        "entry_points": sorted_unique(entries),
        "dead_code": sorted_unique(dead),
        "problems": problems,
        "clusters": clusters,
    })
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

fn problems_of(got: &Value, kind: &str) -> Vec<Value> {
    got["problems"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == kind)
        .cloned()
        .collect()
}

#[test]
fn page_equals_the_hand_assembled_value() {
    let root = scratch("exact");
    fixture(&root);
    let r = root.to_str().unwrap();
    let agent = load(&root);
    let want = expected(&agent, r);
    // the fixture must exercise every section, or the comparison proves little
    for key in [
        "nodes",
        "edges",
        "entry_points",
        "dead_code",
        "problems",
        "clusters",
    ] {
        assert!(
            !want[key].as_array().unwrap().is_empty(),
            "fixture leaves {key} empty"
        );
    }
    assert_eq!(agent.map_page_json(r), want);
}

#[test]
fn import_cycle_yields_a_cycle_problem_with_both_file_ids() {
    let root = scratch("cycle");
    fixture(&root);
    let cycle = problems_of(&page(&root), "cycle");
    assert_eq!(cycle.len(), 1);
    assert_eq!(cycle[0]["nodes"], json!(["a.py", "b.py"]));
    assert_eq!(cycle[0]["note"], "import cycle: a.py -> b.py -> a.py");
    let root_str = root.to_str().unwrap();
    for p in page(&root)["problems"].as_array().unwrap() {
        let note = p["note"].as_str().unwrap();
        assert!(!note.contains(root_str), "note leaks the root: {note}");
    }
}

#[test]
fn file_with_two_dependents_yields_a_hot_spot_problem() {
    let root = scratch("hot");
    fixture(&root);
    let hot = problems_of(&page(&root), "hot_spot");
    assert!(
        hot.iter().any(|p| p["nodes"] == json!(["core.py"])),
        "{hot:?}"
    );
}

#[test]
fn dead_code_findings_are_not_repeated_in_problems() {
    let root = scratch("nodead");
    fixture(&root);
    let got = page(&root);
    let kinds: BTreeSet<String> = got["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["kind"].as_str().unwrap().to_string())
        .collect();
    assert!(!kinds.is_empty());
    assert!(
        !kinds.contains("dead_file") && !kinds.contains("dead_def"),
        "{kinds:?}"
    );
}

#[test]
fn main_guard_is_an_entry_point_id_of_its_file() {
    let root = scratch("entry");
    fixture(&root);
    let got = page(&root);
    assert!(
        strs(&got["entry_points"]).contains(&"app.py".to_string()),
        "{}",
        got["entry_points"]
    );
}

#[test]
fn unused_def_and_orphan_file_are_dead_code_ids() {
    let root = scratch("dead");
    fixture(&root);
    let dead = strs(&page(&root)["dead_code"]);
    assert!(dead.contains(&"app.py#unused@4".to_string()), "{dead:?}");
    assert!(dead.contains(&"orphan.py".to_string()), "{dead:?}");
    assert!(!dead.contains(&"core.py#used@1".to_string()));
}

#[test]
fn possible_confidence_edges_are_kept() {
    let root = scratch("possible");
    fixture(&root);
    let got = page(&root);
    let edges = got["edges"].as_array().unwrap();
    assert!(edges.iter().any(|e| e["confidence"] == "possible"
        && e["from"] == "user.py#go@1"
        && e["to"] == "store.py#save@2"));
    assert!(edges.iter().any(|e| e["confidence"] == "exact"));
}

#[test]
fn files_outside_the_root_are_absent_everywhere() {
    let base = scratch("outside");
    let root = base.join("proj");
    fixture(&root);
    let mut agent = load(&root);
    agent.open(
        base.join("outside.py").to_str().unwrap(),
        "def o():\n    pass\n\nif __name__ == \"__main__\":\n    o()\n",
    );
    let got = agent.map_page_json(root.to_str().unwrap());
    let text = got.to_string();
    assert!(text.contains("app.py"));
    assert!(!text.contains("outside.py"), "{text}");
    assert!(!text.contains(base.to_str().unwrap()));
}

#[test]
fn page_has_no_http_links_key() {
    let root = scratch("nohttp");
    fixture(&root);
    assert!(page(&root).get("http_links").is_none());
}

#[test]
fn empty_project_gives_empty_sections() {
    let root = scratch("empty");
    assert_eq!(
        page(&root),
        json!({"nodes": [], "edges": [], "entry_points": [], "dead_code": [],
               "problems": [], "clusters": []})
    );
}

#[test]
fn two_fresh_loads_give_identical_bytes() {
    let root = scratch("bytes");
    fixture(&root);
    let a = serde_json::to_string(&page(&root)).unwrap();
    let b = serde_json::to_string(&page(&root)).unwrap();
    assert_eq!(a, b);
    assert!(a.contains("\"problems\""));
}
