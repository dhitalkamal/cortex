// flow: depth and node caps. depth cuts are silent leaves; the node cap is
// breadth-first and reported through `omitted`.
#[path = "common/flow.rs"]
mod fl;

use fl::{id, ids, open_all, opts};

// f0 -> f1 -> ... -> f6, one function per line
fn long_chain() -> String {
    let mut s = String::new();
    for k in 0..6 {
        s.push_str(&format!("export function f{k}() {{ f{}(); }}\n", k + 1));
    }
    s.push_str("export function f6() {}\n");
    s
}

fn chain_ids(n: usize) -> Vec<String> {
    (0..n)
        .map(|k| format!("src/long.ts#f{k}@{}", k + 1))
        .collect()
}

fn chain_flow(depth: Option<usize>) -> cortex_agent::Flow {
    open_all(&[("src/long.ts", &long_chain())])
        .flow(
            None,
            &id("src/long.ts#f0@1"),
            false,
            &opts(false, depth, None),
        )
        .unwrap()
}

#[test]
fn depth_zero_is_the_root_only() {
    let got = chain_flow(Some(0));
    assert_eq!(ids(&got), chain_ids(1));
    assert_eq!((got.shown, got.omitted), (1, 0));
}

#[test]
fn depth_one_shows_direct_callees_only() {
    let got = chain_flow(Some(1));
    assert_eq!(ids(&got), chain_ids(2));
    assert_eq!((got.shown, got.omitted), (2, 0));
}

#[test]
fn default_depth_is_four() {
    let got = chain_flow(None);
    assert_eq!(ids(&got), chain_ids(5));
    assert_eq!((got.shown, got.omitted), (5, 0));
}

#[test]
fn an_explicit_depth_beyond_the_default_goes_deeper() {
    assert_eq!(ids(&chain_flow(Some(6))), chain_ids(7));
}

const FAN: &str = "export function m1() {}\nexport function n1() { m1(); }\nexport function n2() {}\nexport function n3() {}\nexport function top() { n1(); n2(); n3(); }\n";

fn fan(cap: usize) -> cortex_agent::Flow {
    open_all(&[("src/fan.ts", FAN)])
        .flow(
            None,
            &id("src/fan.ts#top@5"),
            false,
            &opts(false, None, Some(cap)),
        )
        .unwrap()
}

#[test]
fn node_cap_cuts_the_deepest_first_and_counts_omitted() {
    let got = fan(4);
    assert_eq!(
        ids(&got),
        vec![
            "src/fan.ts#top@5",
            "src/fan.ts#n1@2",
            "src/fan.ts#n2@3",
            "src/fan.ts#n3@4"
        ]
    );
    assert_eq!((got.shown, got.omitted, got.possible_hidden), (4, 1, 0));
}

#[test]
fn a_tighter_cap_drops_last_siblings_too() {
    let got = fan(3);
    assert_eq!(
        ids(&got),
        vec!["src/fan.ts#top@5", "src/fan.ts#n1@2", "src/fan.ts#n2@3"]
    );
    assert_eq!((got.shown, got.omitted), (3, 2));
}

#[test]
fn a_cap_that_fits_omits_nothing() {
    let got = fan(5);
    assert_eq!((got.shown, got.omitted), (5, 0));
}
