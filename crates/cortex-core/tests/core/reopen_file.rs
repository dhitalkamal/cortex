// opening a path the engine already has replaces that file in place. It used
// to hand out a new id, leaving the old copy in the graph with no path: a
// ghost that doubled overview, find-usages and callees.
use cortex_core::Engine;

#[test]
fn reopening_a_path_keeps_its_id_and_one_copy() {
    let mut e = Engine::new();
    let first = e.open("src/lib.rs", "pub fn one() {}\n");
    let again = e.open("src/lib.rs", "pub fn two() {}\n");
    assert_eq!(first, again);
    assert_eq!(e.open_files(), vec![first]);
    let names: Vec<String> = e
        .graph()
        .definitions()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, vec!["two".to_string()]);
}
