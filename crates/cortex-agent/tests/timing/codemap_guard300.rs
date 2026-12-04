// guard tests: the codemap must stay within MAX_CHARS, never fall back to the
// truncation marker, and still name every top-level area on 300-directory
// projects of different shapes.
use std::path::{Path, PathBuf};

use cortex_agent::codemap::MAX_CHARS;
use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cmg300-{}-{tag}", std::process::id()));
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

// names of all `module X` entries, in output order
fn module_names(map: &str) -> Vec<&str> {
    map.lines()
        .filter_map(|l| l.strip_prefix("module "))
        .collect()
}

// cap and truncation-marker checks shared by all fixtures
fn check_size(map: &str) -> usize {
    let len = map.chars().count();
    assert!(len <= MAX_CHARS, "len {len} > {MAX_CHARS}");
    assert!(!map.contains("[truncated"), "map was truncated");
    len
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

// size, marker and top-level coverage checks (module lines only)
fn check(map: &str, areas: &[String]) {
    let len = check_size(map);
    let names = module_names(map);
    let missing: Vec<&String> = areas
        .iter()
        .filter(|a| {
            !names
                .iter()
                .any(|n| *n == a.as_str() || n.starts_with(&format!("{a}/")))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "{} of {} areas missing (first: {:?}), {} entries, len {len}",
        missing.len(),
        areas.len(),
        missing.iter().take(5).collect::<Vec<_>>(),
        names.len()
    );
}

// cap, marker and whole-token presence of every area anywhere in the output,
// so a dense list form such as `areas: a, b, c` also satisfies it
fn check_tokens(map: &str, areas: &[String]) {
    let len = check_size(map);
    let missing: Vec<&String> = areas.iter().filter(|a| !has_token(map, a)).collect();
    assert!(
        missing.is_empty(),
        "{} of {} areas missing (first: {:?}), len {len}",
        missing.len(),
        areas.len(),
        missing.iter().take(5).collect::<Vec<_>>()
    );
}

// 300 nested dirs under 6 areas (50 each, 2 files each); each model file
// imports a module in the next area so there are cross-area edges
#[test]
fn nested_300_dirs_under_six_areas() {
    let root = scratch("nested");
    let areas: Vec<String> = (1..=6).map(|a| format!("app{a}")).collect();
    for (ai, area) in areas.iter().enumerate() {
        let next = (ai + 1) % 6 + 1;
        for n in 0..50 {
            let dir = format!("{area}/pkg/{n:03}");
            put(
                &root,
                &format!("{dir}/model.py"),
                &format!(
                    "from app{next}.pkg.000.view import v_fn\n\ndef m_{ai}_{n}():\n    return {n}\n"
                ),
            );
            put(
                &root,
                &format!("{dir}/view.py"),
                &format!("def v_{ai}_{n}():\n    return {n}\n"),
            );
        }
    }
    check(&map_of(&root), &areas);
}

// worst case: 300 flat top-level dirs with short names, 1 file each
#[test]
fn flat_300_short_named_top_level_dirs() {
    let root = scratch("flat-short");
    let areas: Vec<String> = (0..300).map(|i| format!("d{i:03}")).collect();
    for (i, a) in areas.iter().enumerate() {
        put(
            &root,
            &format!("{a}/mod.py"),
            &format!("def f_{i:03}():\n    return {i}\n"),
        );
    }
    check(&map_of(&root), &areas);
}

// 300 flat top-level dirs with realistic longer names, 1 file each
#[test]
fn flat_300_long_named_top_level_dirs() {
    let root = scratch("flat-long");
    let areas: Vec<String> = (0..300)
        .map(|i| format!("component_library_{i:03}"))
        .collect();
    for (i, a) in areas.iter().enumerate() {
        put(
            &root,
            &format!("{a}/mod.py"),
            &format!("def widget_{i:03}():\n    return {i}\n"),
        );
    }
    check_tokens(&map_of(&root), &areas);
}
