// the report text is byte-identical across repeated calls, fresh loads,
// separate agents and different project roots.
#[path = "common/report.rs"]
mod report;

use cortex_agent::Agent;
use report::{mixed_fixture, RepProj};

#[test]
fn repeated_calls_on_one_agent_give_the_same_bytes() {
    let p = RepProj::new(&mixed_fixture());
    let first = p.report();
    assert!(first.starts_with("# Map report"), "{first}");
    assert_eq!(first, p.report());
}

#[test]
fn a_second_agent_loading_the_same_root_gives_the_same_bytes() {
    let p = RepProj::new(&mixed_fixture());
    let mut other = Agent::new();
    other.load_project(p.root_str());
    assert_eq!(p.report(), other.map_report(p.root_str()));
    assert!(!p.report().is_empty());
}

#[test]
fn reloading_into_the_same_agent_gives_the_same_bytes() {
    let mut p = RepProj::new(&mixed_fixture());
    let before = p.report();
    let root = p.root_str().to_string();
    p.agent.load_project(&root);
    assert_eq!(before, p.report());
    assert!(!before.is_empty());
}

#[test]
fn the_same_project_under_two_roots_gives_the_same_bytes() {
    let a = RepProj::new(&mixed_fixture());
    let b = RepProj::new(&mixed_fixture());
    assert_ne!(a.root, b.root);
    let text = a.report();
    assert!(!text.is_empty());
    assert_eq!(text, b.report());
}

#[test]
fn a_capped_report_is_deterministic_too() {
    let files: Vec<(String, String)> = (0..400)
        .map(|i| (format!("d/u{i}.py"), format!("def f{i}():\n    return 1\n")))
        .collect();
    let a = RepProj::new(&files);
    let b = RepProj::new(&files);
    let text = a.report();
    assert!(text.contains("... and "), "{text}");
    assert_eq!(text, b.report());
}
