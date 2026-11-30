// flow: resolving the start node (id, file, symbol, line, absolute path),
// errors and determinism.
#[path = "common/flow.rs"]
mod fl;

use cortex_agent::TraversalOpts;
use fl::{at, file, flow_of, id, open_all};

const AMB: &str = "export function dup() {}\nexport class A {\n  dup() {}\n}\nexport function user() {\n  dup();\n}\n";

#[test]
fn unknown_symbol_is_an_error() {
    let err = flow_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "nope", None)).unwrap_err();
    assert!(err.starts_with(|c: char| c.is_lowercase()), "{err}");
}

#[test]
fn unknown_id_and_unknown_file_are_errors() {
    assert!(flow_of(&[("src/amb.ts", AMB)], &id("src/amb.ts#ghost@9")).is_err());
    assert!(flow_of(&[("src/amb.ts", AMB)], &file("src/other.ts")).is_err());
}

#[test]
fn ambiguous_symbol_lists_sorted_candidates() {
    let err = flow_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", None)).unwrap_err();
    assert!(err.starts_with(|c: char| c.is_lowercase()), "{err}");
    let one = err.find("src/amb.ts#dup@1").expect(&err);
    let two = err.find("src/amb.ts#dup@3").expect(&err);
    assert!(one < two, "{err}");
}

#[test]
fn line_disambiguates_same_named_defs() {
    let a = flow_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", Some(1))).unwrap();
    let b = flow_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", Some(3))).unwrap();
    assert_eq!(
        (a.root.id.as_str(), a.root.kind.as_str()),
        ("src/amb.ts#dup@1", "function")
    );
    assert_eq!(
        (b.root.id.as_str(), b.root.kind.as_str()),
        ("src/amb.ts#dup@3", "method")
    );
}

#[test]
fn a_line_matching_no_def_is_an_error() {
    assert!(flow_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", Some(2))).is_err());
}

#[test]
fn id_and_symbol_reach_the_same_tree() {
    let by_id = flow_of(&[("src/amb.ts", AMB)], &id("src/amb.ts#user@5")).unwrap();
    let by_sym = flow_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "user", None)).unwrap();
    assert_eq!(by_id, by_sym);
    assert_eq!(by_id.root.children[0].id, "src/amb.ts#dup@1");
}

#[test]
fn paths_are_relative_to_root_and_absolute_paths_under_root_are_accepted() {
    let agent = open_all(&[("/proj/src/amb.ts", AMB)]);
    let opts = TraversalOpts::default();
    let rel = agent
        .flow(Some("/proj"), &at("src/amb.ts", "user", None), false, &opts)
        .unwrap();
    let abs = agent
        .flow(
            Some("/proj"),
            &at("/proj/src/amb.ts", "user", None),
            false,
            &opts,
        )
        .unwrap();
    assert_eq!(rel.root.id, "src/amb.ts#user@5");
    assert_eq!(rel, abs);
    let by_file = agent
        .flow(Some("/proj"), &file("/proj/src/amb.ts"), false, &opts)
        .unwrap();
    assert_eq!(by_file.root.id, "src/amb.ts");
}

#[test]
fn same_input_twice_serializes_byte_identically() {
    let files = [("src/amb.ts", AMB)];
    let from = at("src/amb.ts", "user", None);
    let on = TraversalOpts {
        include_possible: true,
        ..Default::default()
    };
    let one = open_all(&files).flow(None, &from, true, &on).unwrap();
    let two = open_all(&files).flow(None, &from, true, &on).unwrap();
    assert_eq!(one, two);
    assert_eq!(
        serde_json::to_string(&one).unwrap(),
        serde_json::to_string(&two).unwrap()
    );
}
