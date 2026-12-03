// tests for Agent::hubs: most-referenced files (cross-file references only)
// and most-used symbols (usages summed per name), top n, deterministic order.
use cortex_agent::{Agent, Hubs};

const ROOT: &str = "/proj/src";

// call sites per name (the `use` line is not a usage):
//   hub: 2 from a/y.rs, 1 from a/z.rs, 1 self call in a/x.rs
//   y1:  3 from a/z.rs
//   mid: 3 from b/q.rs
// z1, q1 and selfy are never used.
fn project() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "/proj/src/a/x.rs",
            "pub fn hub() -> i32 {\n    1\n}\npub fn selfy() -> i32 {\n    hub()\n}\n",
        ),
        (
            "/proj/src/a/y.rs",
            "use crate::a::x::hub;\npub fn y1() -> i32 {\n    hub() + hub()\n}\n",
        ),
        (
            "/proj/src/a/z.rs",
            "use crate::a::x::hub;\nuse crate::a::y::y1;\npub fn z1() -> i32 {\n    hub() + y1() + y1() + y1()\n}\n",
        ),
        ("/proj/src/b/p.rs", "pub fn mid() -> i32 {\n    2\n}\n"),
        (
            "/proj/src/b/q.rs",
            "use crate::b::p::mid;\npub fn q1() -> i32 {\n    mid() + mid() + mid()\n}\n",
        ),
    ]
}

fn agent_with(files: &[(&str, &str)]) -> Agent {
    let mut agent = Agent::new();
    for (path, text) in files {
        agent.open(path, text);
    }
    agent
}

fn pairs(v: &[(&str, usize)]) -> Vec<(String, usize)> {
    v.iter().map(|(s, n)| (s.to_string(), *n)).collect()
}

#[test]
fn files_ordered_by_count_then_path_zero_omitted() {
    let h = agent_with(&project()).hubs(ROOT, 10);
    // a/x.rs 3 (self call excluded), a/y.rs 3, b/p.rs 3: tie broken by path;
    // a/z.rs and b/q.rs have no incoming references and are omitted
    assert_eq!(
        h.files,
        pairs(&[("a/x.rs", 3), ("a/y.rs", 3), ("b/p.rs", 3)])
    );
}

#[test]
fn symbols_ordered_by_count_then_name_zero_omitted() {
    let h = agent_with(&project()).hubs(ROOT, 10);
    // hub counts all 4 usages (self call included); mid and y1 tie at 3
    assert_eq!(h.symbols, pairs(&[("hub", 4), ("mid", 3), ("y1", 3)]));
}

#[test]
fn both_lists_truncate_to_n() {
    let h = agent_with(&project()).hubs(ROOT, 2);
    assert_eq!(h.files, pairs(&[("a/x.rs", 3), ("a/y.rs", 3)]));
    assert_eq!(h.symbols, pairs(&[("hub", 4), ("mid", 3)]));
}

#[test]
fn n_zero_gives_empty_lists() {
    let h = agent_with(&project()).hubs(ROOT, 0);
    assert_eq!(
        h,
        Hubs {
            files: vec![],
            symbols: vec![]
        }
    );
}

#[test]
fn self_reference_alone_does_not_make_a_file_a_hub() {
    let agent = agent_with(&[(
        "/proj/src/s.rs",
        "pub fn lonely() -> i32 {\n    1\n}\npub fn again() -> i32 {\n    lonely() + lonely()\n}\n",
    )]);
    let h = agent.hubs(ROOT, 10);
    assert_eq!(h.files, Vec::<(String, usize)>::new());
    // the symbol still counts every resolved usage
    assert_eq!(h.symbols, pairs(&[("lonely", 2)]));
}

#[test]
fn same_named_defs_in_different_files_are_summed() {
    let agent = agent_with(&[
        ("/proj/src/m/a1.rs", "pub fn shared() -> i32 {\n    1\n}\n"),
        (
            "/proj/src/m/a2.rs",
            "use crate::m::a1::shared;\npub fn a2() -> i32 {\n    shared() + shared()\n}\n",
        ),
        ("/proj/src/m/b1.rs", "pub fn shared() -> i32 {\n    2\n}\n"),
        (
            "/proj/src/m/b2.rs",
            "use crate::m::b1::shared;\npub fn b2() -> i32 {\n    shared()\n}\n",
        ),
    ]);
    let h = agent.hubs(ROOT, 10);
    assert_eq!(h.symbols, pairs(&[("shared", 3)]));
    assert_eq!(h.files, pairs(&[("m/a1.rs", 2), ("m/b1.rs", 1)]));
}

#[test]
fn files_outside_root_are_ignored() {
    let mut files = project();
    // outside file calls hub 5 times and defines ext, which only outside code uses
    files.push((
        "/other/o.rs",
        "use crate::a::x::hub;\npub fn ext() -> i32 {\n    hub() + hub() + hub() + hub() + hub()\n}\n",
    ));
    files.push((
        "/other/o2.rs",
        "use crate::o::ext;\npub fn o2() -> i32 {\n    ext() + ext()\n}\n",
    ));
    let h = agent_with(&files).hubs(ROOT, 10);
    assert_eq!(
        h.files,
        pairs(&[("a/x.rs", 3), ("a/y.rs", 3), ("b/p.rs", 3)])
    );
    assert_eq!(h.symbols, pairs(&[("hub", 4), ("mid", 3), ("y1", 3)]));
}
