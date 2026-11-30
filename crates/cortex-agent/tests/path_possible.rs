// path: possible (name-only) edges are off by default, reported as
// possible_path_exists, and labelled when included; max_depth caps the hops.
#[path = "common/path.rs"]
mod pt;

use cortex_agent::Agent;
use pt::{at, found, id, not_found, open_all, opts, path_of, step, step_ids};

const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";
const CHAIN: &str =
    "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n}\n";

fn project() -> Agent {
    open_all(&[("src/lib.ts", LIB), ("src/app.ts", APP)])
}

#[test]
fn a_path_needing_a_possible_edge_is_not_found_by_default() {
    let got = project()
        .path_between(
            None,
            &id("src/app.ts#go@2"),
            &id("src/lib.ts#run@2"),
            &opts(false, None),
        )
        .unwrap();
    assert_eq!(got, not_found("src/app.ts#go@2", "src/lib.ts#run@2", true));
}

#[test]
fn the_possible_edge_is_followed_and_labelled_when_included() {
    let got = project()
        .path_between(
            None,
            &id("src/app.ts#go@2"),
            &id("src/lib.ts#run@2"),
            &opts(true, None),
        )
        .unwrap();
    let run = step(
        "src/lib.ts#run@2",
        "method",
        "calls",
        "possible",
        ("src/app.ts", 3, 5),
    );
    assert_eq!(got, found("src/app.ts#go@2", "src/lib.ts#run@2", vec![run]));
}

#[test]
fn an_exact_path_is_found_without_possible_edges() {
    let got = project()
        .path_between(
            None,
            &id("src/app.ts#go@2"),
            &id("src/lib.ts#K@1"),
            &opts(false, None),
        )
        .unwrap();
    let mk = step(
        "src/lib.ts#mk@4",
        "function",
        "calls",
        "exact",
        ("src/app.ts", 4, 3),
    );
    let k = step(
        "src/lib.ts#K@1",
        "class",
        "calls",
        "exact",
        ("src/lib.ts", 4, 38),
    );
    assert_eq!(got, found("src/app.ts#go@2", "src/lib.ts#K@1", vec![mk, k]));
}

#[test]
fn no_possible_path_is_reported_when_nothing_connects() {
    let got = project()
        .path_between(
            None,
            &id("src/lib.ts#run@2"),
            &id("src/app.ts#go@2"),
            &opts(false, None),
        )
        .unwrap();
    assert_eq!(got, not_found("src/lib.ts#run@2", "src/app.ts#go@2", false));
}

#[test]
fn max_depth_cuts_a_longer_path() {
    let agent = open_all(&[("src/chain.ts", CHAIN)]);
    let from = at("src/chain.ts", "a", None);
    let to = at("src/chain.ts", "c", None);
    let cut = agent
        .path_between(None, &from, &to, &opts(false, Some(1)))
        .unwrap();
    assert!(!cut.found);
    assert!(cut.steps.is_empty());
    let ok = agent
        .path_between(None, &from, &to, &opts(false, Some(2)))
        .unwrap();
    assert_eq!(step_ids(&ok), vec!["src/chain.ts#b@2", "src/chain.ts#c@1"]);
}

// f0 calls f1 calls ... f13: 13 hops end to end
fn long_chain() -> String {
    let mut text = String::new();
    for k in 0..13 {
        text.push_str(&format!("export function f{k}() {{\n  f{}();\n}}\n", k + 1));
    }
    text.push_str("export function f13() {}\n");
    text
}

#[test]
fn the_default_depth_is_twelve_hops() {
    let text = long_chain();
    let files = [("src/long.ts", text.as_str())];
    let from = at("src/long.ts", "f0", None);
    let twelve = path_of(&files, &from, &at("src/long.ts", "f12", None)).unwrap();
    assert!(twelve.found);
    assert_eq!(twelve.steps.len(), 12);
    let thirteen = path_of(&files, &from, &at("src/long.ts", "f13", None)).unwrap();
    assert!(!thirteen.found);
    assert!(thirteen.steps.is_empty());
}

#[test]
fn a_larger_max_depth_reaches_the_far_end() {
    let text = long_chain();
    let agent = open_all(&[("src/long.ts", text.as_str())]);
    let got = agent
        .path_between(
            None,
            &at("src/long.ts", "f0", None),
            &at("src/long.ts", "f13", None),
            &opts(false, Some(20)),
        )
        .unwrap();
    assert_eq!(got.steps.len(), 13);
}
