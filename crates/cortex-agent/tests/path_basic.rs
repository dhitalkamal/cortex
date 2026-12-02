// path: calls chains, the shortest route, the sorted tie-break, zero hops and
// the not-found result.
#[path = "common/path.rs"]
mod pt;

use cortex_agent::TraversalOpts;
use pt::{at, found, id, not_found, open_all, path_of, step, step_ids};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const TWO: &str = "export function end() {}\nexport function mid() {\n  end();\n}\nexport function top() {\n  mid();\n  end();\n}\n";
// m2 is defined and called before m1, so source order and id order disagree
const TIE: &str = "export function end() {}\nexport function m2() {\n  end();\n}\nexport function m1() {\n  end();\n}\nexport function top() {\n  m2();\n  m1();\n}\n";

#[test]
fn a_direct_call_is_a_one_step_path_with_evidence() {
    let got = path_of(
        &[("src/chain.ts", CHAIN)],
        &id("src/chain.ts#b@2"),
        &id("src/chain.ts#c@1"),
    )
    .unwrap();
    let c = step(
        "src/chain.ts#c@1",
        "function",
        "calls",
        "exact",
        ("src/chain.ts", 3, 3),
    );
    assert_eq!(got, found("src/chain.ts#b@2", "src/chain.ts#c@1", vec![c]));
}

#[test]
fn a_chain_of_calls_gives_every_step_in_order() {
    let got = path_of(
        &[("src/chain.ts", CHAIN)],
        &at("src/chain.ts", "a", None),
        &at("src/chain.ts", "c", None),
    )
    .unwrap();
    let b = step(
        "src/chain.ts#b@2",
        "function",
        "calls",
        "exact",
        ("src/chain.ts", 6, 3),
    );
    let c = step(
        "src/chain.ts#c@1",
        "function",
        "calls",
        "exact",
        ("src/chain.ts", 3, 3),
    );
    assert_eq!(
        got,
        found("src/chain.ts#a@5", "src/chain.ts#c@1", vec![b, c])
    );
}

#[test]
fn the_shortest_of_two_routes_wins() {
    let got = path_of(
        &[("src/two.ts", TWO)],
        &at("src/two.ts", "top", None),
        &at("src/two.ts", "end", None),
    )
    .unwrap();
    let end = step(
        "src/two.ts#end@1",
        "function",
        "calls",
        "exact",
        ("src/two.ts", 7, 3),
    );
    assert_eq!(
        got,
        found("src/two.ts#top@5", "src/two.ts#end@1", vec![end])
    );
}

#[test]
fn equal_length_routes_break_the_tie_by_sorted_order() {
    let from = at("src/tie.ts", "top", None);
    let to = at("src/tie.ts", "end", None);
    for _ in 0..3 {
        let got = path_of(&[("src/tie.ts", TIE)], &from, &to).unwrap();
        assert_eq!(step_ids(&got), vec!["src/tie.ts#m1@5", "src/tie.ts#end@1"]);
        assert_eq!(got.steps[0].evidence_line, 10);
        assert_eq!(got.steps[1].evidence_line, 6);
    }
}

#[test]
fn the_tie_break_does_not_depend_on_the_order_files_were_opened() {
    let a = "export function end() {}\nexport function ta() {\n  end();\n}\n";
    let b = "import { end } from \"./a\";\nexport function tb() {\n  end();\n}\n";
    let main = "import { ta } from \"./a\";\nimport { tb } from \"./b\";\nexport function go() {\n  tb();\n  ta();\n}\n";
    let files = [("src/a.ts", a), ("src/b.ts", b), ("src/main.ts", main)];
    let mut rev = files;
    rev.reverse();
    let from = at("src/main.ts", "go", None);
    let to = at("src/a.ts", "end", None);
    let fwd = path_of(&files, &from, &to).unwrap();
    assert_eq!(step_ids(&fwd), vec!["src/a.ts#ta@2", "src/a.ts#end@1"]);
    assert_eq!(fwd, path_of(&rev, &from, &to).unwrap());
}

#[test]
fn from_equal_to_is_found_with_zero_steps() {
    let got = path_of(
        &[("src/chain.ts", CHAIN)],
        &at("src/chain.ts", "b", None),
        &id("src/chain.ts#b@2"),
    )
    .unwrap();
    assert_eq!(got, found("src/chain.ts#b@2", "src/chain.ts#b@2", vec![]));
}

#[test]
fn no_path_gives_found_false_and_no_steps() {
    let got = path_of(
        &[("src/chain.ts", CHAIN)],
        &at("src/chain.ts", "c", None),
        &at("src/chain.ts", "a", None),
    )
    .unwrap();
    assert_eq!(
        got,
        not_found("src/chain.ts#c@1", "src/chain.ts#a@5", false)
    );
}

#[test]
fn edges_are_followed_forward_only() {
    let agent = open_all(&[("src/chain.ts", CHAIN)]);
    let opts = TraversalOpts::default();
    let fwd = agent
        .path_between(
            None,
            &id("src/chain.ts#a@5"),
            &id("src/chain.ts#b@2"),
            &opts,
        )
        .unwrap();
    let back = agent
        .path_between(
            None,
            &id("src/chain.ts#b@2"),
            &id("src/chain.ts#a@5"),
            &opts,
        )
        .unwrap();
    assert!(fwd.found);
    assert!(!back.found);
    assert!(back.steps.is_empty());
}
