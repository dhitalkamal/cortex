// affected: max_depth cuts deeper nodes silently, max_nodes caps the listing
// and reports what was dropped, deepest first.
#[path = "common/affected.rs"]
mod af;

use af::{affected_of, func, group, id, node_ids, open_all, opts, result};
use cortex_agent::TraversalOpts;

// c1..c3 call leaf, d1 calls c1, e1 calls d1
const FAN: &str = "export function leaf() {}\nexport function c1() {\n  leaf();\n}\nexport function c2() {\n  leaf();\n}\nexport function c3() {\n  leaf();\n}\nexport function d1() {\n  c1();\n}\nexport function e1() {\n  d1();\n}\n";

// f0 <- f1 <- ... <- f{n-1}: each calls the one before it
fn ladder(n: usize) -> String {
    let mut out = String::from("export function f0() {}\n");
    for i in 1..n {
        out.push_str(&format!("export function f{i}() {{\n  f{}();\n}}\n", i - 1));
    }
    out
}

#[test]
fn max_depth_cuts_deeper_nodes_without_counting_them_as_omitted() {
    let got = open_all(&[("src/caps.ts", FAN)])
        .affected(None, &id("src/caps.ts#leaf@1"), &opts(false, Some(1), None))
        .unwrap();
    let c1 = func("src/caps.ts#c1@2", 1, "calls", ("src/caps.ts", 3, 3));
    let c2 = func("src/caps.ts#c2@5", 1, "calls", ("src/caps.ts", 6, 3));
    let c3 = func("src/caps.ts#c3@8", 1, "calls", ("src/caps.ts", 9, 3));
    assert_eq!(
        got,
        result(
            "src/caps.ts#leaf@1",
            vec![group("src/caps.ts", vec![c1, c2, c3])],
            0,
            0
        )
    );
}

#[test]
fn the_default_depth_is_five() {
    let src = ladder(8);
    let files = [("src/lad.ts", src.as_str())];
    let got = affected_of(&files, &id("src/lad.ts#f0@1")).unwrap();
    let ids = node_ids(&got);
    // f{i} is defined at line 2 + 3 * (i - 1)
    assert_eq!(ids.len(), 5, "{ids:?}");
    assert_eq!(ids.last(), Some(&"src/lad.ts#f5@14"));
    assert_eq!(got.omitted, 0);
    let deeper = open_all(&files)
        .affected(None, &id("src/lad.ts#f0@1"), &opts(false, Some(7), None))
        .unwrap();
    assert_eq!(deeper.shown, 7);
}

#[test]
fn max_nodes_drops_the_deepest_nodes_first_and_counts_them() {
    let got = open_all(&[("src/caps.ts", FAN)])
        .affected(None, &id("src/caps.ts#leaf@1"), &opts(false, None, Some(4)))
        .unwrap();
    let c1 = func("src/caps.ts#c1@2", 1, "calls", ("src/caps.ts", 3, 3));
    let c2 = func("src/caps.ts#c2@5", 1, "calls", ("src/caps.ts", 6, 3));
    let c3 = func("src/caps.ts#c3@8", 1, "calls", ("src/caps.ts", 9, 3));
    let d1 = func("src/caps.ts#d1@11", 2, "calls", ("src/caps.ts", 12, 3));
    // e1 (depth 3) is the one dropped
    assert_eq!(
        got,
        result(
            "src/caps.ts#leaf@1",
            vec![group("src/caps.ts", vec![c1, c2, c3, d1])],
            1,
            0
        )
    );
}

#[test]
fn within_the_cut_depth_the_later_nodes_in_sort_order_go_first() {
    let got = open_all(&[("src/caps.ts", FAN)])
        .affected(None, &id("src/caps.ts#leaf@1"), &opts(false, None, Some(2)))
        .unwrap();
    let c1 = func("src/caps.ts#c1@2", 1, "calls", ("src/caps.ts", 3, 3));
    let c2 = func("src/caps.ts#c2@5", 1, "calls", ("src/caps.ts", 6, 3));
    assert_eq!(
        got,
        result(
            "src/caps.ts#leaf@1",
            vec![group("src/caps.ts", vec![c1, c2])],
            3,
            0
        )
    );
}

#[test]
fn a_cap_at_or_above_the_result_size_omits_nothing() {
    let agent = open_all(&[("src/caps.ts", FAN)]);
    let target = id("src/caps.ts#leaf@1");
    let capped = agent
        .affected(None, &target, &opts(false, None, Some(5)))
        .unwrap();
    assert_eq!((capped.shown, capped.omitted), (5, 0));
    let default = agent
        .affected(None, &target, &TraversalOpts::default())
        .unwrap();
    assert_eq!(capped, default);
}
