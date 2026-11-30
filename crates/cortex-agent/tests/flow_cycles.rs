// flow: a node already on the path from the root is a cycle leaf, not expanded.
#[path = "common/flow.rs"]
mod fl;

use fl::{cycle_step, flow, flow_of, hop, id, step};

const REC: &str = "export function f(n: number) {\n  f(n);\n}\nexport function p() {\n  q();\n}\nexport function q() {\n  p();\n}\n";

#[test]
fn direct_recursion_is_a_cycle_leaf() {
    let got = flow_of(&[("src/rec.ts", REC)], &id("src/rec.ts#f@1")).unwrap();
    let leaf = cycle_step(
        "src/rec.ts#f@1",
        "function",
        hop("calls", "exact", "src/rec.ts", 2, 3),
    );
    let root = step("src/rec.ts#f@1", "function", None, vec![leaf]);
    assert_eq!(got, flow(root, 2, 0, 0));
    assert!(!got.root.cycle);
}

#[test]
fn mutual_recursion_stops_when_the_root_comes_back() {
    let got = flow_of(&[("src/rec.ts", REC)], &id("src/rec.ts#p@4")).unwrap();
    let back = cycle_step(
        "src/rec.ts#p@4",
        "function",
        hop("calls", "exact", "src/rec.ts", 8, 3),
    );
    let q = step(
        "src/rec.ts#q@7",
        "function",
        Some(hop("calls", "exact", "src/rec.ts", 5, 3)),
        vec![back],
    );
    let root = step("src/rec.ts#p@4", "function", None, vec![q]);
    assert_eq!(got, flow(root, 3, 0, 0));
}

#[test]
fn a_node_reached_on_two_branches_is_expanded_on_both() {
    // a diamond, not a cycle: shared is never its own ancestor.
    let src = "export function shared() {}\nexport function l() {\n  shared();\n}\nexport function r() {\n  shared();\n}\nexport function top() {\n  l();\n  r();\n}\n";
    let got = flow_of(&[("src/d.ts", src)], &id("src/d.ts#top@8")).unwrap();
    assert_eq!(
        fl::ids(&got),
        vec![
            "src/d.ts#top@8",
            "src/d.ts#l@2",
            "src/d.ts#shared@1",
            "src/d.ts#r@5",
            "src/d.ts#shared@1"
        ]
    );
    assert!(got.root.children.iter().all(|c| !c.children[0].cycle));
}
