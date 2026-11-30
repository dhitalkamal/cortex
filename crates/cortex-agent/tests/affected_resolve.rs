// affected: resolving the target (id, symbol, line, file, root), errors, and
// determinism.
#[path = "common/affected.rs"]
mod af;

use af::{affected_of, at, file, id, node_ids, open_all};
use cortex_agent::TraversalOpts;

const AMB: &str = "export function dup() {}\nexport class A {\n  dup() {}\n}\nexport function user() {\n  dup();\n}\n";

#[test]
fn an_unknown_symbol_is_a_lowercase_error() {
    let err = affected_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "nope", None)).unwrap_err();
    assert!(err.starts_with(|c: char| c.is_lowercase()), "{err}");
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn an_unknown_id_or_file_is_an_error() {
    let files = [("src/amb.ts", AMB)];
    assert!(affected_of(&files, &id("src/amb.ts#ghost@9")).is_err());
    assert!(affected_of(&files, &file("src/other.ts")).is_err());
}

#[test]
fn an_ambiguous_symbol_lists_the_candidates() {
    let err = affected_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", None)).unwrap_err();
    assert!(
        err.contains("src/amb.ts#dup@1") && err.contains("src/amb.ts#dup@3"),
        "{err}"
    );
}

#[test]
fn a_line_picks_among_same_named_defs() {
    let got = affected_of(&[("src/amb.ts", AMB)], &at("src/amb.ts", "dup", Some(1))).unwrap();
    assert_eq!(got.target, "src/amb.ts#dup@1");
    assert_eq!(node_ids(&got), vec!["src/amb.ts#user@5"]);
}

#[test]
fn absolute_paths_under_root_resolve_like_relative_ones() {
    let agent = open_all(&[("/proj/src/amb.ts", AMB)]);
    let opts = TraversalOpts::default();
    let rel = agent
        .affected(Some("/proj"), &at("src/amb.ts", "dup", Some(1)), &opts)
        .unwrap();
    let abs = agent
        .affected(
            Some("/proj"),
            &at("/proj/src/amb.ts", "dup", Some(1)),
            &opts,
        )
        .unwrap();
    assert_eq!(rel, abs);
    assert_eq!(rel.target, "src/amb.ts#dup@1");
    assert_eq!(rel.shown, 1);
}

#[test]
fn results_serialize_byte_identically_across_runs_and_open_orders() {
    let callers = "import { target } from \"./lib\";\nexport function zed() {\n  target();\n}\nexport function alpha() {\n  target();\n}\n";
    let files = [
        ("src/lib.ts", "export function target() {}\n"),
        ("src/z.ts", callers),
        ("src/a.ts", callers),
    ];
    let mut rev = files;
    rev.reverse();
    let target = id("src/lib.ts#target@1");
    let a = serde_json::to_string(&affected_of(&files, &target).unwrap()).unwrap();
    let b = serde_json::to_string(&affected_of(&files, &target).unwrap()).unwrap();
    let c = serde_json::to_string(&affected_of(&rev, &target).unwrap()).unwrap();
    assert_eq!(a, b);
    assert_eq!(a, c);
}
