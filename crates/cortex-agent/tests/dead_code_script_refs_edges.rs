// edges of script-named entry files: paths are normalized and never escape
// the project root, and a bin-only package stays open (its lib exports stay
// public) as it was before script entries counted as api files.
#[path = "common/dead.rs"]
mod dead;

use std::fs;
use std::path::Component;

use dead::DeadProj;

fn has_parent_component(path: &str) -> bool {
    std::path::Path::new(path)
        .components()
        .any(|c| c == Component::ParentDir)
}

#[test]
fn script_paths_with_dot_dot_are_normalized_or_ignored() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{\"name\":\"x\",\"scripts\":{\"a\":\"nub src/../scripts/real.ts\",\"b\":\"nub ../escape.ts\"}}\n",
        ),
        ("scripts/real.ts", "export const r = 1;\n"),
    ]);
    let paths: Vec<String> = p
        .agent
        .entry_points(None)
        .into_iter()
        .map(|e| e.path)
        .collect();
    let bad: Vec<&String> = paths.iter().filter(|s| has_parent_component(s)).collect();
    assert_eq!(bad, Vec::<&String>::new(), "entry paths keep `..`");
}

#[test]
fn script_path_escaping_through_the_middle_is_ignored() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{\"name\":\"x\",\"scripts\":{\"a\":\"nub a/../../outside_cortex_edge.ts\"}}\n",
        ),
        ("a/keep.ts", "export const k = 1;\n"),
    ]);
    let outside = p.root.parent().unwrap().join("outside_cortex_edge.ts");
    fs::write(&outside, "export const o = 1;\n").unwrap();
    // reload so the project sees the file on disk
    let mut agent = cortex_agent::Agent::new();
    agent.load_project(p.root.to_str().unwrap());
    let paths: Vec<String> = agent
        .entry_points(None)
        .into_iter()
        .map(|e| e.path)
        .collect();
    let _ = fs::remove_file(&outside);
    let bad: Vec<&String> = paths
        .iter()
        .filter(|s| has_parent_component(s) || s.contains("outside_cortex_edge"))
        .collect();
    assert_eq!(bad, Vec::<&String>::new(), "escaped the project root");
}

#[test]
fn bin_only_package_keeps_lib_exports_public() {
    let p = DeadProj::new(&[
        ("package.json", "{\"name\":\"x\",\"bin\":\"src/cli.ts\"}\n"),
        ("src/cli.ts", "console.log(1);\n"),
        ("src/lib.ts", "export function libApi() {}\n"),
    ]);
    let rows = p.rows();
    let names: Vec<&str> = rows.iter().map(|r| r.3.as_str()).collect();
    assert!(!names.contains(&"libApi"), "libApi reported dead: {rows:?}");
}
