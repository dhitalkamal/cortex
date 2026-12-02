// path: resolving both ends (id, symbol, line, file, root), errors naming
// the end at fault, and determinism.
#[path = "common/path.rs"]
mod pt;

use cortex_agent::TraversalOpts;
use pt::{at, file, id, open_all, path_of};

const AMB: &str = "export function dup() {}\nexport class A {\n  dup() {}\n}\nexport function user() {\n  dup();\n}\n";

fn words(err: &str) -> Vec<&str> {
    err.split(|c: char| !c.is_alphanumeric()).collect()
}

#[test]
fn an_unknown_start_is_an_error_naming_from() {
    let files = [("src/amb.ts", AMB)];
    let err = path_of(
        &files,
        &at("src/amb.ts", "nope", None),
        &id("src/amb.ts#user@5"),
    )
    .unwrap_err();
    assert!(err.starts_with(|c: char| c.is_lowercase()), "{err}");
    assert!(words(&err).contains(&"from"), "{err}");
}

#[test]
fn an_unknown_end_is_an_error_naming_to() {
    let files = [("src/amb.ts", AMB)];
    let err = path_of(&files, &id("src/amb.ts#user@5"), &id("src/amb.ts#ghost@9")).unwrap_err();
    assert!(words(&err).contains(&"to"), "{err}");
    assert!(!words(&err).contains(&"from"), "{err}");
}

#[test]
fn an_unknown_file_is_an_error_on_either_end() {
    let files = [("src/amb.ts", AMB)];
    let a = path_of(&files, &file("src/other.ts"), &id("src/amb.ts#user@5")).unwrap_err();
    let b = path_of(&files, &id("src/amb.ts#user@5"), &file("src/other.ts")).unwrap_err();
    assert!(words(&a).contains(&"from"), "{a}");
    assert!(words(&b).contains(&"to"), "{b}");
}

#[test]
fn an_ambiguous_start_lists_candidates_and_names_from() {
    let files = [("src/amb.ts", AMB)];
    let err = path_of(
        &files,
        &at("src/amb.ts", "dup", None),
        &id("src/amb.ts#user@5"),
    )
    .unwrap_err();
    assert!(words(&err).contains(&"from"), "{err}");
    assert!(
        err.contains("src/amb.ts#dup@1") && err.contains("src/amb.ts#dup@3"),
        "{err}"
    );
}

#[test]
fn an_ambiguous_end_names_to() {
    let files = [("src/amb.ts", AMB)];
    let err = path_of(
        &files,
        &id("src/amb.ts#user@5"),
        &at("src/amb.ts", "dup", None),
    )
    .unwrap_err();
    assert!(words(&err).contains(&"to"), "{err}");
    assert!(!words(&err).contains(&"from"), "{err}");
}

#[test]
fn a_line_picks_among_same_named_defs_on_the_end() {
    let files = [("src/amb.ts", AMB)];
    let got = path_of(
        &files,
        &id("src/amb.ts#user@5"),
        &at("src/amb.ts", "dup", Some(1)),
    )
    .unwrap();
    assert_eq!(got.to, "src/amb.ts#dup@1");
    assert!(got.found);
}

#[test]
fn absolute_paths_under_root_resolve_like_relative_ones() {
    let agent = open_all(&[("/proj/src/amb.ts", AMB)]);
    let opts = TraversalOpts::default();
    let rel = agent
        .path_between(
            Some("/proj"),
            &at("src/amb.ts", "user", None),
            &at("src/amb.ts", "dup", Some(1)),
            &opts,
        )
        .unwrap();
    let abs = agent
        .path_between(
            Some("/proj"),
            &at("/proj/src/amb.ts", "user", None),
            &at("/proj/src/amb.ts", "dup", Some(1)),
            &opts,
        )
        .unwrap();
    assert_eq!(rel, abs);
    assert!(rel.found);
    assert_eq!(rel.to, "src/amb.ts#dup@1");
}

#[test]
fn results_serialize_byte_identically_across_runs_and_open_orders() {
    let tie = "export function end() {}\nexport function m2() {\n  end();\n}\nexport function m1() {\n  end();\n}\nexport function top() {\n  m2();\n  m1();\n}\n";
    let other = "export function z() {}\n";
    let files = [("src/tie.ts", tie), ("src/z.ts", other)];
    let mut rev = files;
    rev.reverse();
    let from = at("src/tie.ts", "top", None);
    let to = at("src/tie.ts", "end", None);
    let a = serde_json::to_string(&path_of(&files, &from, &to).unwrap()).unwrap();
    let b = serde_json::to_string(&path_of(&files, &from, &to).unwrap()).unwrap();
    let c = serde_json::to_string(&path_of(&rev, &from, &to).unwrap()).unwrap();
    assert_eq!(a, b);
    assert_eq!(a, c);
}
