// affected: possible (name-only member) edges are left out by default and
// counted in possible_extra, walked and labelled with include_possible.
#[path = "common/affected.rs"]
mod af;

use af::{affected_of, func, group, id, node, node_ids, open_all, opts, result};

const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";
const OUTER: &str = "import { go } from \"./app\";\nexport function outer() {\n  go(1);\n}\n";

fn files() -> [(&'static str, &'static str); 3] {
    [
        ("src/lib.ts", LIB),
        ("src/app.ts", APP),
        ("src/outer.ts", OUTER),
    ]
}

#[test]
fn possible_edges_are_not_walked_by_default_and_are_counted() {
    let got = affected_of(&files(), &id("src/lib.ts#run@2")).unwrap();
    // go is reached only by the possible call; outer and its file only
    // through go
    assert!(got.files.is_empty(), "{got:?}");
    assert_eq!((got.shown, got.omitted), (0, 0));
    assert_eq!(got.possible_extra, 3);
}

#[test]
fn possible_edges_are_walked_and_labelled_when_included() {
    let got = open_all(&files())
        .affected(None, &id("src/lib.ts#run@2"), &opts(true, None, None))
        .unwrap();
    let go = node(
        "src/app.ts#go@2",
        "function",
        1,
        "calls",
        "possible",
        ("src/app.ts", 3, 5),
    );
    // later hops are exact edges; only the first hop to run was name-only
    let outer_file = node(
        "src/outer.ts",
        "file",
        2,
        "imports",
        "exact",
        ("src/outer.ts", 1, 10),
    );
    let outer = func("src/outer.ts#outer@2", 2, "calls", ("src/outer.ts", 3, 3));
    assert_eq!(
        got,
        result(
            "src/lib.ts#run@2",
            vec![
                group("src/app.ts", vec![go]),
                group("src/outer.ts", vec![outer_file, outer]),
            ],
            0,
            0
        )
    );
}

#[test]
fn possible_extra_is_zero_when_no_possible_edge_adds_anything() {
    // mk has exact dependents only, so including possible edges changes nothing
    let off = affected_of(&files(), &id("src/lib.ts#mk@4")).unwrap();
    assert_eq!(off.possible_extra, 0);
    let on = open_all(&files())
        .affected(None, &id("src/lib.ts#mk@4"), &opts(true, None, None))
        .unwrap();
    assert_eq!(on, off);
    // depth 1: app.ts (imports mk) and go (calls it); depth 2: outer.ts
    // (imports go) and outer (calls go), all over exact edges
    assert_eq!(
        node_ids(&off),
        [
            "src/app.ts",
            "src/app.ts#go@2",
            "src/outer.ts",
            "src/outer.ts#outer@2"
        ]
    );
}

#[test]
fn the_possible_count_respects_max_depth_and_is_not_capped() {
    let agent = open_all(&files());
    let target = id("src/lib.ts#run@2");
    let depth1 = agent
        .affected(None, &target, &opts(false, Some(1), None))
        .unwrap();
    assert_eq!((depth1.shown, depth1.possible_extra), (0, 1));
    let capped = agent
        .affected(None, &target, &opts(false, None, Some(1)))
        .unwrap();
    assert_eq!(
        (capped.shown, capped.omitted, capped.possible_extra),
        (0, 0, 3)
    );
}

#[test]
fn the_extra_is_zero_when_possible_edges_are_included_even_if_capped() {
    let got = open_all(&files())
        .affected(None, &id("src/lib.ts#run@2"), &opts(true, None, Some(1)))
        .unwrap();
    assert_eq!(got.possible_extra, 0);
    assert_eq!((got.shown, got.omitted), (1, 2));
}

#[test]
fn a_class_is_not_a_dependent_of_its_own_method() {
    let got = open_all(&files())
        .affected(None, &id("src/lib.ts#run@2"), &opts(true, None, None))
        .unwrap();
    assert!(!node_ids(&got).contains(&"src/lib.ts#K@1"), "{got:?}");
}
