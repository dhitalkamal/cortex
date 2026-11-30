// affected: reverse transitive callers, depth, the minimum-depth rule, the
// grouping and sort order, cycles and the empty result.
#[path = "common/affected.rs"]
mod af;

use af::{affected_of, at, empty, func, group, id, node, node_ids, result};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const TWO_ROUTES: &str = "export function t() {}\nexport function m() {\n  t();\n}\nexport function top() {\n  m();\n  t();\n}\nexport function high() {\n  top();\n}\n";
const CYCLE: &str = "export function p() {\n  q();\n}\nexport function q() {\n  p();\n}\nexport function r() {\n  p();\n}\n";
const TARGET: &str = "export function target() {}\n";
// zed is defined before alpha, so (depth, line, id) and name order disagree
const CALLERS: &str = "import { target } from \"./lib\";\nexport function zed() {\n  target();\n}\nexport function alpha() {\n  target();\n}\n";

#[test]
fn a_direct_caller_is_depth_one_with_the_first_call_as_evidence() {
    let got = affected_of(&[("src/chain.ts", CHAIN)], &id("src/chain.ts#b@2")).unwrap();
    let a = func("src/chain.ts#a@5", 1, "calls", ("src/chain.ts", 6, 3));
    assert_eq!(
        got,
        result(
            "src/chain.ts#b@2",
            vec![group("src/chain.ts", vec![a])],
            0,
            0
        )
    );
}

#[test]
fn transitive_callers_get_increasing_depth() {
    let got = affected_of(&[("src/chain.ts", CHAIN)], &at("src/chain.ts", "c", None)).unwrap();
    let b = func("src/chain.ts#b@2", 1, "calls", ("src/chain.ts", 3, 3));
    let a = func("src/chain.ts#a@5", 2, "calls", ("src/chain.ts", 6, 3));
    assert_eq!(
        got,
        result(
            "src/chain.ts#c@1",
            vec![group("src/chain.ts", vec![b, a])],
            0,
            0
        )
    );
}

#[test]
fn a_node_reachable_by_two_routes_is_counted_once_at_its_minimum_depth() {
    let got = affected_of(&[("src/t.ts", TWO_ROUTES)], &id("src/t.ts#t@1")).unwrap();
    let m = func("src/t.ts#m@2", 1, "calls", ("src/t.ts", 3, 3));
    // top calls t directly (depth 1) and through m (depth 2): depth 1 wins
    let top = func("src/t.ts#top@5", 1, "calls", ("src/t.ts", 7, 3));
    let high = func("src/t.ts#high@9", 2, "calls", ("src/t.ts", 10, 3));
    assert_eq!(
        got,
        result(
            "src/t.ts#t@1",
            vec![group("src/t.ts", vec![m, top, high])],
            0,
            0
        )
    );
}

#[test]
fn files_are_sorted_by_path_and_nodes_by_depth_line_then_id() {
    // z.ts is opened first so open order cannot explain the result
    let files = [
        ("src/lib.ts", TARGET),
        ("src/z.ts", CALLERS),
        ("src/a.ts", CALLERS),
    ];
    let got = affected_of(&files, &id("src/lib.ts#target@1")).unwrap();
    let nodes = |p: &str| {
        vec![
            node(p, "file", 1, "imports", "exact", (p, 1, 10)),
            func(&format!("{p}#zed@2"), 1, "calls", (p, 3, 3)),
            func(&format!("{p}#alpha@5"), 1, "calls", (p, 6, 3)),
        ]
    };
    assert_eq!(
        got,
        result(
            "src/lib.ts#target@1",
            vec![
                group("src/a.ts", nodes("src/a.ts")),
                group("src/z.ts", nodes("src/z.ts")),
            ],
            0,
            0
        )
    );
}

#[test]
fn a_cycle_terminates_and_never_lists_the_target() {
    let got = affected_of(&[("src/cyc.ts", CYCLE)], &id("src/cyc.ts#p@1")).unwrap();
    let q = func("src/cyc.ts#q@4", 1, "calls", ("src/cyc.ts", 5, 3));
    let r = func("src/cyc.ts#r@7", 1, "calls", ("src/cyc.ts", 8, 3));
    assert_eq!(
        got,
        result(
            "src/cyc.ts#p@1",
            vec![group("src/cyc.ts", vec![q, r])],
            0,
            0
        )
    );
    assert!(!node_ids(&got).contains(&"src/cyc.ts#p@1"));
}

#[test]
fn a_target_nothing_depends_on_gives_an_empty_result() {
    let got = affected_of(&[("src/chain.ts", CHAIN)], &id("src/chain.ts#a@5")).unwrap();
    assert_eq!(got, empty("src/chain.ts#a@5"));
    assert!(got.files.is_empty());
}
