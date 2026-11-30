// explain: resolving the target (id, file, symbol, line, absolute path),
// errors, the file card and determinism.
#[path = "common/explain.rs"]
mod ex;

use cortex_agent::TraversalOpts;
use ex::{at, breakdown, explain_of, file, func, id, link, open_all, opts};

const AMB: &str = "export function dup() {}\nexport class A {\n  dup() {}\n}\nexport function user() {\n  dup();\n}\n";
const X_TS: &str = "export const a = 1;\n";
const USER_TS: &str = "export function load() {\n  return import(\"./x\");\n}\n";
const LIB: &str = "export function helper() {}\n";
const APP: &str = "import { helper } from \"./lib\";\nhelper();\n";

#[test]
fn unknown_symbol_is_an_error() {
    let err = explain_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "nope", None)).unwrap_err();
    assert!(err.starts_with(|c: char| c.is_lowercase()), "{err}");
}

#[test]
fn unknown_id_and_unknown_file_are_errors() {
    assert!(explain_of(&[("src/amb.ts", AMB)], &id("src/amb.ts#ghost@9")).is_err());
    assert!(explain_of(&[("src/amb.ts", AMB)], &file("src/other.ts")).is_err());
}

#[test]
fn ambiguous_symbol_lists_sorted_candidates() {
    let err = explain_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", None)).unwrap_err();
    let one = err.find("src/amb.ts#dup@1").expect(&err);
    let two = err.find("src/amb.ts#dup@3").expect(&err);
    assert!(one < two, "{err}");
}

#[test]
fn line_disambiguates_same_named_defs() {
    let a = explain_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", Some(1))).unwrap();
    let b = explain_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", Some(3))).unwrap();
    assert_eq!(a.node.id, "src/amb.ts#dup@1");
    assert_eq!(b.node.id, "src/amb.ts#dup@3");
    assert_eq!(b.node.container.as_deref(), Some("A"));
}

#[test]
fn id_and_symbol_reach_the_same_card() {
    let by_id = explain_of(&[("src/amb.ts", AMB)], &id("src/amb.ts#user@5")).unwrap();
    let by_sym = explain_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "user", None)).unwrap();
    assert_eq!(by_id, by_sym);
}

#[test]
fn absolute_paths_under_root_are_accepted() {
    let agent = open_all(&[("/proj/src/amb.ts", AMB)]);
    let o = TraversalOpts::default();
    let rel = agent
        .explain(Some("/proj"), &at("src/amb.ts", "user", None), &o)
        .unwrap();
    let abs = agent
        .explain(Some("/proj"), &at("/proj/src/amb.ts", "user", None), &o)
        .unwrap();
    assert_eq!(rel.node.id, "src/amb.ts#user@5");
    assert_eq!(rel, abs);
}

#[test]
fn file_card_lists_top_level_calls_and_has_no_signature() {
    let files = [("src/lib.ts", LIB), ("src/app.ts", APP)];
    let got = explain_of(&files, &file("src/app.ts")).unwrap();
    assert_eq!(got.node.id, "src/app.ts");
    assert_eq!(got.node.kind, "file");
    assert_eq!(got.signature, None);
    assert_eq!(
        got.uses,
        vec![func("src/lib.ts#helper@1", "calls", ("src/app.ts", 2, 1))]
    );
    assert!(got.imported_by.is_empty());
}

#[test]
fn file_card_lists_the_files_importing_it() {
    let files = [("src/x.ts", X_TS), ("src/user.ts", USER_TS)];
    let got = explain_of(&files, &file("src/x.ts")).unwrap();
    assert_eq!(
        got.imported_by,
        vec![link(
            "src/user.ts",
            "file",
            "imports",
            "exact",
            ("src/user.ts", 2, 17)
        )]
    );
    assert_eq!(got.signature, None);
    assert_eq!(got.confidence, breakdown(1, 0, 0, 0));
}

#[test]
fn same_input_twice_serializes_byte_identically() {
    let files = [("src/amb.ts", AMB)];
    let from = at("src/amb.ts", "dup", Some(1));
    let on = opts(true, None);
    let one = open_all(&files).explain(None, &from, &on).unwrap();
    let two = open_all(&files).explain(None, &from, &on).unwrap();
    assert_eq!(one, two);
    assert_eq!(
        serde_json::to_string(&one).unwrap(),
        serde_json::to_string(&two).unwrap()
    );
}
