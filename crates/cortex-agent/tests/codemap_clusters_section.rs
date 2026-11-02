// codemap clusters and hubs sections: appended after the module entries,
// bounded (12 cluster blocks, top 5 hubs), and the map must still fit
// MAX_CHARS and name every top-level area.
use std::path::{Path, PathBuf};

use cortex_agent::codemap::MAX_CHARS;
use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cmcs-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn loaded(root: &Path) -> Agent {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent
}

// `name (n), name (n)` rendering used by the hub lines
fn join_pairs(v: &[(String, usize)]) -> String {
    v.iter()
        .map(|(k, n)| format!("{k} ({n})"))
        .collect::<Vec<_>>()
        .join(", ")
}

// two groups (ga, gb) of 3 files each; inside a group every file uses the
// hub defined in x.py, nothing crosses groups
#[test]
fn small_project_lists_clusters_and_hubs() {
    let root = scratch("small");
    for g in ["ga", "gb"] {
        put(
            &root,
            &format!("{g}/x.py"),
            &format!("def hub_{g}():\n    return 1\n"),
        );
        for f in ["y", "z"] {
            put(
                &root,
                &format!("{g}/{f}.py"),
                &format!(
                    "from {g}.x import hub_{g}\n\ndef use_{g}_{f}():\n    return hub_{g}() + hub_{g}()\n"
                ),
            );
        }
    }
    let r = root.to_str().unwrap();
    let agent = loaded(&root);
    let map = agent.codemap_full(r);
    let clusters = agent.clusters(r);
    assert!(
        map.starts_with(&agent.codemap(r)),
        "full map must begin with the plain modules map"
    );
    let hubs = agent.hubs(r, 5);
    assert_eq!(clusters.len(), 2, "fixture should give two clusters");
    assert!(!hubs.files.is_empty() && !hubs.symbols.is_empty());

    let lines: Vec<&str> = map.lines().collect();
    let cpos = lines
        .iter()
        .position(|l| *l == "clusters")
        .expect("no `clusters` line");
    let hpos = lines
        .iter()
        .position(|l| *l == "hubs")
        .expect("no `hubs` line");
    assert!(cpos < hpos, "clusters section must come before hubs");
    let last_module = lines
        .iter()
        .rposition(|l| l.starts_with("module "))
        .unwrap();
    assert!(last_module < cpos, "sections go after the module entries");

    // one block per cluster, in name order: cluster / files / main files
    let mut sorted: Vec<_> = clusters.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let section = &lines[cpos + 1..hpos];
    for (i, c) in sorted.iter().enumerate() {
        assert_eq!(section[i * 3], format!("cluster {}", c.name));
        assert_eq!(section[i * 3 + 1], "files: 3");
        let main: Vec<&str> = c.files.iter().take(3).map(String::as_str).collect();
        assert_eq!(
            section[i * 3 + 2],
            format!("main files: {}", main.join(", "))
        );
    }

    assert!(
        lines.contains(&format!("hub files: {}", join_pairs(&hubs.files)).as_str()),
        "hub files line missing in:\n{map}"
    );
    assert!(
        lines.contains(&format!("hub symbols: {}", join_pairs(&hubs.symbols)).as_str()),
        "hub symbols line missing in:\n{map}"
    );
}

// 6 areas x 50 dirs x 2 files; view.py uses model.py of its own dir only, so
// there are about 300 clusters
#[test]
fn large_project_bounds_sections_and_keeps_modules() {
    let root = scratch("large");
    let areas: Vec<String> = (1..=6).map(|a| format!("app{a}")).collect();
    for (ai, area) in areas.iter().enumerate() {
        for n in 0..50 {
            let dir = format!("{area}/pkg/d{n:03}");
            put(
                &root,
                &format!("{dir}/model.py"),
                &format!("def m_{ai}_{n}():\n    return {n}\n"),
            );
            put(
                &root,
                &format!("{dir}/view.py"),
                &format!(
                    "from {area}.pkg.d{n:03}.model import m_{ai}_{n}\n\ndef v_{ai}_{n}():\n    return m_{ai}_{n}()\n"
                ),
            );
        }
    }
    let r = root.to_str().unwrap();
    let agent = loaded(&root);
    let total = agent.clusters(r).len();
    assert!(
        total > 12,
        "fixture should give more than 12 clusters, got {total}"
    );
    let map = agent.codemap_full(r);

    let len = map.chars().count();
    assert!(len <= MAX_CHARS, "len {len} > {MAX_CHARS}");
    assert!(!map.contains("[truncated"), "map was truncated");

    let names: Vec<&str> = map
        .lines()
        .filter_map(|l| l.strip_prefix("module "))
        .collect();
    for a in &areas {
        assert!(
            names
                .iter()
                .any(|n| *n == a || n.starts_with(&format!("{a}/"))),
            "module line for {a} missing"
        );
    }

    let lines: Vec<&str> = map.lines().collect();
    assert!(lines.contains(&"clusters"), "no `clusters` line");
    assert!(lines.contains(&"hubs"), "no `hubs` line");
    let blocks = lines.iter().filter(|l| l.starts_with("cluster ")).count();
    assert!((1..=12).contains(&blocks), "{blocks} cluster blocks");
    let more = format!("({} more clusters)", total - blocks);
    assert!(lines.contains(&more.as_str()), "missing `{more}` line");
}
