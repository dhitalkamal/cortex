// tests for Agent::clusters: naming of reference-graph communities as
// "<dominant dir>:<most-referenced symbol>", unique and stable names.
use cortex_agent::{Agent, Cluster};

const ROOT: &str = "/proj/src";

// two tight groups (dir a, dir b) with one weak cross link (b/q.rs -> a::x::hub).
// (path, text) pairs in a fixed order; tests may open them in any order.
fn two_groups() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/proj/src/a/x.rs", "pub fn hub() -> i32 {\n    1\n}\n"),
        (
            "/proj/src/a/y.rs",
            "use crate::a::x::hub;\npub fn y1() -> i32 {\n    hub() + hub()\n}\n",
        ),
        (
            "/proj/src/a/z.rs",
            "use crate::a::x::hub;\nuse crate::a::y::y1;\npub fn z1() -> i32 {\n    hub() + hub() + y1()\n}\n",
        ),
        ("/proj/src/b/p.rs", "pub fn engine() -> i32 {\n    2\n}\n"),
        (
            "/proj/src/b/q.rs",
            "use crate::a::x::hub;\nuse crate::b::p::engine;\npub fn q1() -> i32 {\n    engine() + engine() + hub()\n}\n",
        ),
        (
            "/proj/src/b/r.rs",
            "use crate::b::p::engine;\nuse crate::b::q::q1;\npub fn r1() -> i32 {\n    engine() + engine() + q1()\n}\n",
        ),
    ]
}

// two disjoint groups in one dir, each defining a fn named `shared`.
fn clash() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/proj/src/m/a1.rs", "pub fn shared() -> i32 {\n    1\n}\n"),
        (
            "/proj/src/m/a2.rs",
            "use crate::m::a1::shared;\npub fn a2() -> i32 {\n    shared() + shared()\n}\n",
        ),
        (
            "/proj/src/m/a3.rs",
            "use crate::m::a1::shared;\npub fn a3() -> i32 {\n    shared() + shared()\n}\n",
        ),
        ("/proj/src/m/b1.rs", "pub fn shared() -> i32 {\n    2\n}\n"),
        (
            "/proj/src/m/b2.rs",
            "use crate::m::b1::shared;\npub fn b2() -> i32 {\n    shared() + shared()\n}\n",
        ),
        (
            "/proj/src/m/b3.rs",
            "use crate::m::b1::shared;\npub fn b3() -> i32 {\n    shared() + shared()\n}\n",
        ),
    ]
}

fn clusters_of(files: &[(&str, &str)], reversed: bool) -> Vec<Cluster> {
    let mut agent = Agent::new();
    let mut list: Vec<_> = files.to_vec();
    if reversed {
        list.reverse();
    }
    for (path, text) in list {
        agent.open(path, text);
    }
    agent.clusters(ROOT)
}

fn names(cs: &[Cluster]) -> Vec<String> {
    cs.iter().map(|c| c.name.clone()).collect()
}

#[test]
fn two_groups_get_dir_and_top_symbol_names() {
    let cs = clusters_of(&two_groups(), false);
    assert_eq!(names(&cs), vec!["a:hub", "b:engine"]);
}

#[test]
fn members_are_root_relative_sorted_and_top_symbol_set() {
    let cs = clusters_of(&two_groups(), false);
    assert_eq!(cs[0].files, vec!["a/x.rs", "a/y.rs", "a/z.rs"]);
    assert_eq!(cs[0].top_symbol.as_deref(), Some("hub"));
    assert_eq!(cs[1].files, vec!["b/p.rs", "b/q.rs", "b/r.rs"]);
    assert_eq!(cs[1].top_symbol.as_deref(), Some("engine"));
}

#[test]
fn names_are_unique() {
    let cs = clusters_of(&clash(), false);
    let mut n = names(&cs);
    n.sort();
    n.dedup();
    assert_eq!(n.len(), cs.len());
}

#[test]
fn stable_across_runs_and_open_order() {
    let first = names(&clusters_of(&two_groups(), false));
    assert_eq!(first, names(&clusters_of(&two_groups(), false)));
    assert_eq!(first, names(&clusters_of(&two_groups(), true)));
    let c1 = names(&clusters_of(&clash(), false));
    assert_eq!(c1, names(&clusters_of(&clash(), true)));
}

#[test]
fn clash_suffixes_later_cluster_by_smallest_member_path() {
    let cs = clusters_of(&clash(), false);
    assert_eq!(names(&cs), vec!["m:shared", "m:shared-2"]);
    assert_eq!(cs[0].files, vec!["m/a1.rs", "m/a2.rs", "m/a3.rs"]);
    assert_eq!(cs[1].files, vec!["m/b1.rs", "m/b2.rs", "m/b3.rs"]);
}

#[test]
fn clash_naming_holds_when_opened_in_reverse() {
    let cs = clusters_of(&clash(), true);
    assert_eq!(names(&cs), vec!["m:shared", "m:shared-2"]);
    assert_eq!(cs[0].files, vec!["m/a1.rs", "m/a2.rs", "m/a3.rs"]);
}

#[test]
fn only_files_under_root_count() {
    let mut agent = Agent::new();
    for (p, t) in two_groups() {
        agent.open(p, t);
    }
    // a file outside the root must not appear in any cluster
    agent.open("/other/z.rs", "pub fn stray() -> i32 {\n    3\n}\n");
    let cs = agent.clusters(ROOT);
    assert_eq!(names(&cs), vec!["a:hub", "b:engine"]);
    assert!(cs
        .iter()
        .all(|c| c.files.iter().all(|f| !f.contains("other"))));
}
