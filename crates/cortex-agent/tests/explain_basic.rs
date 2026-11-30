// explain: the card for a def. kind and location, signature, callers grouped
// by file, callees, call-site dedupe, references and imports.
#[path = "common/explain.rs"]
mod ex;

use ex::{at, breakdown, explain_of, func, group, id, link};

const CHAIN: &str = "export function c() {}\nexport function b() {\n  c();\n}\nexport function a() {\n  b();\n  b();\n}\n";
const LIB: &str = "export function target() {}\n";
const A_TS: &str = "import { target } from \"./lib\";\nexport function zed() {\n  target();\n}\nexport function alpha() {\n  target();\n}\n";
const B_TS: &str = "import { target } from \"./lib\";\nexport function beta() {\n  target();\n}\n";

#[test]
fn card_has_node_info_and_signature() {
    let got = explain_of(&[("src/chain.ts", CHAIN)], &id("src/chain.ts#b@2")).unwrap();
    assert_eq!(got.node.id, "src/chain.ts#b@2");
    assert_eq!(got.node.kind, "function");
    assert_eq!(got.node.name, "b");
    assert_eq!(got.node.path, "src/chain.ts");
    assert_eq!(got.node.line, 2);
    assert!(got.node.public);
    let sig = got.signature.expect("signature for a def");
    assert_eq!(sig.trim(), "export function b() {");
}

#[test]
fn callers_are_grouped_by_file_and_sorted_with_evidence() {
    let files = [("src/lib.ts", LIB), ("src/b.ts", B_TS), ("src/a.ts", A_TS)];
    let got = explain_of(&files, &id("src/lib.ts#target@1")).unwrap();
    assert_eq!(
        got.used_by,
        vec![
            group(
                "src/a.ts",
                2,
                vec![
                    func("src/a.ts#alpha@5", "calls", ("src/a.ts", 6, 3)),
                    func("src/a.ts#zed@2", "calls", ("src/a.ts", 3, 3)),
                ]
            ),
            group(
                "src/b.ts",
                1,
                vec![func("src/b.ts#beta@2", "calls", ("src/b.ts", 3, 3))]
            ),
        ]
    );
    assert_eq!((got.omitted, got.possible_hidden), (0, 0));
}

#[test]
fn callees_are_listed_with_evidence() {
    let got = explain_of(&[("src/chain.ts", CHAIN)], &id("src/chain.ts#b@2")).unwrap();
    assert_eq!(
        got.uses,
        vec![func("src/chain.ts#c@1", "calls", ("src/chain.ts", 3, 3))]
    );
    assert_eq!(
        got.used_by,
        vec![group(
            "src/chain.ts",
            1,
            vec![func("src/chain.ts#a@5", "calls", ("src/chain.ts", 6, 3))]
        )]
    );
    assert_eq!(got.confidence, breakdown(1, 0, 1, 0));
}

#[test]
fn two_call_sites_by_one_caller_count_once_with_the_first_evidence() {
    let got = explain_of(&[("src/chain.ts", CHAIN)], &at("src/chain.ts", "b", None)).unwrap();
    assert_eq!(got.used_by.len(), 1);
    assert_eq!(got.used_by[0].count, 1);
    assert_eq!(got.used_by[0].users.len(), 1);
    assert_eq!(got.used_by[0].users[0].line, 6);
    assert_eq!(got.confidence.incoming_exact, 1);
}

#[test]
fn calls_and_references_both_appear_as_used_by_with_their_edge_kind() {
    let src = "export function t() {}\nexport function w() {\n  t();\n  const h = t;\n}\n";
    let got = explain_of(&[("src/r.ts", src)], &id("src/r.ts#t@1")).unwrap();
    assert_eq!(
        got.used_by,
        vec![group(
            "src/r.ts",
            2,
            vec![
                func("src/r.ts#w@2", "calls", ("src/r.ts", 3, 3)),
                func("src/r.ts#w@2", "references", ("src/r.ts", 4, 13)),
            ]
        )]
    );
    assert_eq!(got.confidence.incoming_exact, 2);
}

#[test]
fn files_importing_the_def_are_listed_as_imported_by() {
    let files = [("src/lib.ts", LIB), ("src/b.ts", B_TS), ("src/a.ts", A_TS)];
    let got = explain_of(&files, &id("src/lib.ts#target@1")).unwrap();
    assert_eq!(
        got.imported_by,
        vec![
            link("src/a.ts", "file", "imports", "exact", ("src/a.ts", 1, 10)),
            link("src/b.ts", "file", "imports", "exact", ("src/b.ts", 1, 10)),
        ]
    );
}

#[test]
fn a_def_with_no_relations_has_empty_sections_and_a_zero_breakdown() {
    let got = explain_of(&[("src/lib.ts", LIB)], &id("src/lib.ts#target@1")).unwrap();
    assert!(got.used_by.is_empty());
    assert!(got.uses.is_empty());
    assert!(got.imported_by.is_empty());
    assert!(got.supertypes.is_empty());
    assert!(got.subtypes.is_empty());
    assert_eq!(got.confidence, breakdown(0, 0, 0, 0));
    assert_eq!((got.omitted, got.possible_hidden), (0, 0));
}
