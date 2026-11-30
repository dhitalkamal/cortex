// flow: the forward call tree. linear chains, repeated call sites, child order,
// file roots and the calls-only default.
#[path = "common/flow.rs"]
mod fl;

use fl::{at, cycle_step, file, flow, flow_of, hop, id, opts, step};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";

#[test]
fn linear_chain_is_a_tree_with_evidence() {
    let got = flow_of(&[("src/chain.ts", CHAIN)], &id("src/chain.ts#a@5")).unwrap();
    let c = step(
        "src/chain.ts#c@1",
        "function",
        Some(hop("calls", "exact", "src/chain.ts", 3, 3)),
        vec![],
    );
    let b = step(
        "src/chain.ts#b@2",
        "function",
        Some(hop("calls", "exact", "src/chain.ts", 6, 3)),
        vec![c],
    );
    let a = step("src/chain.ts#a@5", "function", None, vec![b]);
    assert_eq!(got, flow(a, 3, 0, 0));
}

#[test]
fn two_call_sites_to_one_callee_give_one_child_with_the_first_evidence() {
    let got = flow_of(&[("src/chain.ts", CHAIN)], &id("src/chain.ts#a@5")).unwrap();
    assert_eq!(got.root.children.len(), 1);
    assert_eq!(
        got.root.children[0].via,
        Some(hop("calls", "exact", "src/chain.ts", 6, 3))
    );
}

#[test]
fn children_are_sorted_by_node_id_not_call_order() {
    let src = "export function zed() {}\nexport function alpha() {}\nexport function top() {\n  zed();\n  alpha();\n}\n";
    let got = flow_of(&[("src/s.ts", src)], &id("src/s.ts#top@3")).unwrap();
    let alpha = step(
        "src/s.ts#alpha@2",
        "function",
        Some(hop("calls", "exact", "src/s.ts", 5, 3)),
        vec![],
    );
    let zed = step(
        "src/s.ts#zed@1",
        "function",
        Some(hop("calls", "exact", "src/s.ts", 4, 3)),
        vec![],
    );
    let top = step("src/s.ts#top@3", "function", None, vec![alpha, zed]);
    assert_eq!(got, flow(top, 3, 0, 0));
}

#[test]
fn rust_chain_resolves_by_symbol_and_path() {
    let src = "fn leaf() {}\nfn mid() {\n    leaf();\n}\nfn top() {\n    mid();\n}\n";
    let got = flow_of(&[("a.rs", src)], &at("a.rs", "top", None)).unwrap();
    let leaf = step(
        "a.rs#leaf@1",
        "function",
        Some(hop("calls", "exact", "a.rs", 3, 5)),
        vec![],
    );
    let mid = step(
        "a.rs#mid@2",
        "function",
        Some(hop("calls", "exact", "a.rs", 6, 5)),
        vec![leaf],
    );
    let top = step("a.rs#top@5", "function", None, vec![mid]);
    assert_eq!(got, flow(top, 3, 0, 0));
}

#[test]
fn file_node_follows_its_top_level_calls_only() {
    let src = "export function f(n: number) {\n  f(n);\n}\nexport function p() {\n  q();\n}\nexport function q() {\n  p();\n}\nf(1);\np();\n";
    let got = flow_of(&[("src/rec.ts", src)], &file("src/rec.ts")).unwrap();
    assert_eq!(got.root.id, "src/rec.ts");
    assert_eq!(got.root.kind, "file");
    assert_eq!(got.root.via, None);
    let f = step(
        "src/rec.ts#f@1",
        "function",
        Some(hop("calls", "exact", "src/rec.ts", 10, 1)),
        vec![cycle_step(
            "src/rec.ts#f@1",
            "function",
            hop("calls", "exact", "src/rec.ts", 2, 3),
        )],
    );
    let p = step(
        "src/rec.ts#p@4",
        "function",
        Some(hop("calls", "exact", "src/rec.ts", 11, 1)),
        vec![step(
            "src/rec.ts#q@7",
            "function",
            Some(hop("calls", "exact", "src/rec.ts", 5, 3)),
            vec![cycle_step(
                "src/rec.ts#p@4",
                "function",
                hop("calls", "exact", "src/rec.ts", 8, 3),
            )],
        )],
    );
    assert_eq!(got.root.children, vec![f, p]);
    assert_eq!((got.shown, got.omitted, got.possible_hidden), (6, 0, 0));
}

#[test]
fn file_without_top_level_calls_is_a_lone_root() {
    let got = flow_of(&[("src/chain.ts", CHAIN)], &file("src/chain.ts")).unwrap();
    assert!(got.root.children.is_empty());
    assert_eq!((got.shown, got.omitted, got.possible_hidden), (1, 0, 0));
}

#[test]
fn contains_imports_and_inherits_are_never_followed() {
    let lib = "export class K {\n  run() {}\n}\nexport class L extends K {}\n";
    let app = "import { L } from \"./lib\";\nexport function go() {}\n";
    let agent = fl::open_all(&[("src/lib.ts", lib), ("src/app.ts", app)]);
    let from = file("src/app.ts");
    let got = agent
        .flow(None, &from, true, &opts(true, None, None))
        .unwrap();
    assert!(got.root.children.is_empty(), "{:?}", got.root.children);
    let lib_file = agent
        .flow(None, &file("src/lib.ts"), true, &opts(true, None, None))
        .unwrap();
    assert!(lib_file.root.children.is_empty());
}
