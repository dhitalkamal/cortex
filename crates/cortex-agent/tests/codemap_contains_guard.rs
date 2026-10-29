// guard tests: an area with 40 child directories keeps every child name in
// the codemap under a tight MAX_CHARS budget, across several tightness levels
// (more other areas -> deeper into the rollup and fallback forms).
use std::path::{Path, PathBuf};

use cortex_agent::codemap::MAX_CHARS;
use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cmcg-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn map_of(root: &Path) -> String {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent.codemap(root.to_str().unwrap())
}

// true when `name` occurs in `map` not adjacent to [A-Za-z0-9_] on either side
fn has_token(map: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    map.match_indices(name).any(|(i, m)| {
        let before = map[..i].chars().next_back();
        let after = map[i + m.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

// 40 distinct child names, none a prefix or suffix of another
fn child_names() -> Vec<String> {
    let a = |i: usize| (b'a' + i as u8) as char;
    (0..40)
        .map(|i| format!("feat_{}{}zq", a(i / 26), a(i % 26)))
        .collect()
}

// src/features/<40 children> (3 files, several defs each) plus `others`
// top-level areas of one file each, then assert cap, no marker, all names
fn run(tag: &str, others: usize) {
    let root = scratch(tag);
    let kids = child_names();
    for (k, kid) in kids.iter().enumerate() {
        for f in 0..3 {
            put(
                &root,
                &format!("src/features/{kid}/file{f}.py"),
                &format!(
                    "def run_{k}_{f}():\n    return 1\n\ndef stop_{k}_{f}():\n    return 2\n\nclass Box{k}x{f}:\n    pass\n"
                ),
            );
        }
    }
    for i in 0..others {
        put(
            &root,
            &format!("area_{i:03}/mod.py"),
            &format!("def other_{i:03}():\n    return {i}\n"),
        );
    }
    let map = map_of(&root);
    let len = map.chars().count();
    assert!(len <= MAX_CHARS, "len {len} > {MAX_CHARS}");
    assert!(!map.contains("[truncated"), "map was truncated");
    let missing: Vec<&String> = kids.iter().filter(|k| !has_token(&map, k)).collect();
    assert!(
        missing.is_empty(),
        "{} of {} children missing (first: {:?}), len {len}, others {others}",
        missing.len(),
        kids.len(),
        missing.iter().take(5).collect::<Vec<_>>()
    );
}

#[test]
fn contains_names_survive_with_no_other_areas() {
    run("o000", 0);
}

#[test]
fn contains_names_survive_with_60_other_areas() {
    run("o060", 60);
}

#[test]
fn contains_names_survive_with_120_other_areas() {
    run("o120", 120);
}

#[test]
fn contains_names_survive_with_180_other_areas() {
    run("o180", 180);
}

#[test]
fn contains_names_survive_with_250_other_areas() {
    run("o250", 250);
}

#[test]
fn contains_names_survive_with_400_other_areas() {
    run("o400", 400);
}
