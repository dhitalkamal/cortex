// explain: the size cap (max_nodes) fills used_by, uses, imported_by,
// supertypes, subtypes in that order and counts what it drops.
#[path = "common/explain.rs"]
mod ex;

use ex::{explain_of, func, group, id, listed, open_all, opts};

const FANOUT: &str = "export function f1() {}\nexport function f2() {}\nexport function f3() {}\nexport function f4() {}\nexport function f5() {}\nexport function top() {\n  f1();\n  f2();\n  f3();\n  f4();\n  f5();\n}\n";
const FANIN: &str = "export function t() {}\nexport function c1() {\n  t();\n}\nexport function c2() {\n  t();\n}\nexport function c3() {\n  t();\n}\nexport function down() {}\nexport function m() {\n  down();\n  t();\n}\n";

#[test]
fn uses_beyond_the_cap_are_counted_as_omitted() {
    let agent = open_all(&[("src/f.ts", FANOUT)]);
    let got = agent
        .explain(None, &id("src/f.ts#top@6"), &opts(false, Some(3)))
        .unwrap();
    assert_eq!(
        got.uses,
        vec![
            func("src/f.ts#f1@1", "calls", ("src/f.ts", 7, 3)),
            func("src/f.ts#f2@2", "calls", ("src/f.ts", 8, 3)),
            func("src/f.ts#f3@3", "calls", ("src/f.ts", 9, 3)),
        ]
    );
    assert_eq!(got.omitted, 2);
}

#[test]
fn the_default_cap_is_forty() {
    let mut src = String::new();
    for i in 0..45 {
        src.push_str(&format!("export function g{i:02}() {{}}\n"));
    }
    src.push_str("export function top() {\n");
    for i in 0..45 {
        src.push_str(&format!("  g{i:02}();\n"));
    }
    src.push_str("}\n");
    let got = explain_of(&[("src/big.ts", &src)], &id("src/big.ts#top@46")).unwrap();
    assert_eq!(got.uses.len(), 40);
    assert_eq!(got.omitted, 5);
}

#[test]
fn a_cap_larger_than_the_card_omits_nothing() {
    let agent = open_all(&[("src/f.ts", FANOUT)]);
    let got = agent
        .explain(None, &id("src/f.ts#top@6"), &opts(false, Some(100)))
        .unwrap();
    assert_eq!(got.uses.len(), 5);
    assert_eq!(got.omitted, 0);
}

#[test]
fn the_group_count_includes_users_dropped_by_the_cap() {
    let agent = open_all(&[("src/n.ts", FANIN)]);
    // t has four callers in one file (c1, c2, c3, m); cap 3 keeps three
    let got = agent
        .explain(None, &id("src/n.ts#t@1"), &opts(false, Some(3)))
        .unwrap();
    assert_eq!(
        got.used_by,
        vec![group(
            "src/n.ts",
            4,
            vec![
                func("src/n.ts#c1@2", "calls", ("src/n.ts", 3, 3)),
                func("src/n.ts#c2@5", "calls", ("src/n.ts", 6, 3)),
                func("src/n.ts#c3@8", "calls", ("src/n.ts", 9, 3)),
            ]
        )]
    );
    assert_eq!(got.omitted, 1);
    assert_eq!(listed(&got), 3);
}

#[test]
fn the_cap_is_shared_across_sections_with_used_by_first() {
    let agent = open_all(&[("src/n.ts", FANIN)]);
    // m has no callers and calls down and t: cap 1 keeps one use
    let got = agent
        .explain(None, &id("src/n.ts#m@12"), &opts(false, Some(1)))
        .unwrap();
    assert_eq!(listed(&got), 1);
    assert_eq!(got.omitted, 1);
    // t has callers, so with cap 1 only used_by is filled
    let t = agent
        .explain(None, &id("src/n.ts#t@1"), &opts(false, Some(1)))
        .unwrap();
    assert_eq!(t.used_by[0].users.len(), 1);
    assert!(t.uses.is_empty());
}
