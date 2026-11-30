// path: which edge kinds count. imports, references and inherits are followed,
// contains never is, and a file can be an endpoint.
#[path = "common/path.rs"]
mod pt;

use pt::{at, file, found, id, not_found, path_of, step};

const LIB: &str = "export function b() {}\n";
const USER: &str = "import { b } from \"./lib\";\nexport const n = 1;\n";
const REFS: &str =
    "export function u() {}\nexport function w() {\n  const h = u;\n  return h;\n}\n";
const HERITAGE: &str = "export class Base {}\nexport class Sub extends Base {}\n";
const SIBLINGS: &str = "export function a() {}\nexport function b() {}\n";

#[test]
fn an_imports_edge_leads_from_the_file_to_the_def() {
    let got = path_of(
        &[("src/lib.ts", LIB), ("src/user.ts", USER)],
        &file("src/user.ts"),
        &at("src/lib.ts", "b", None),
    )
    .unwrap();
    let b = step(
        "src/lib.ts#b@1",
        "function",
        "imports",
        "exact",
        ("src/user.ts", 1, 10),
    );
    assert_eq!(got, found("src/user.ts", "src/lib.ts#b@1", vec![b]));
}

#[test]
fn a_references_edge_is_followed() {
    let got = path_of(
        &[("src/r.ts", REFS)],
        &at("src/r.ts", "w", None),
        &at("src/r.ts", "u", None),
    )
    .unwrap();
    let u = step(
        "src/r.ts#u@1",
        "function",
        "references",
        "exact",
        ("src/r.ts", 3, 13),
    );
    assert_eq!(got, found("src/r.ts#w@2", "src/r.ts#u@1", vec![u]));
}

#[test]
fn an_inherits_edge_leads_from_the_sub_to_the_base() {
    let got = path_of(
        &[("src/h.ts", HERITAGE)],
        &at("src/h.ts", "Sub", None),
        &at("src/h.ts", "Base", None),
    )
    .unwrap();
    // the same site is also a references edge; inherits sorts first
    let base = step(
        "src/h.ts#Base@1",
        "class",
        "inherits",
        "exact",
        ("src/h.ts", 2, 26),
    );
    assert_eq!(got, found("src/h.ts#Sub@2", "src/h.ts#Base@1", vec![base]));
}

#[test]
fn the_base_does_not_reach_the_sub() {
    let got = path_of(
        &[("src/h.ts", HERITAGE)],
        &at("src/h.ts", "Base", None),
        &at("src/h.ts", "Sub", None),
    )
    .unwrap();
    assert_eq!(got, not_found("src/h.ts#Base@1", "src/h.ts#Sub@2", false));
}

#[test]
fn contains_edges_are_never_used() {
    let files = [("src/s.ts", SIBLINGS)];
    let a = at("src/s.ts", "a", None);
    let b = at("src/s.ts", "b", None);
    let sibling = path_of(&files, &a, &b).unwrap();
    assert_eq!(sibling, not_found("src/s.ts#a@1", "src/s.ts#b@2", false));
    // the file contains the def, but containment is not a route
    let down = path_of(&files, &file("src/s.ts"), &a).unwrap();
    assert_eq!(down, not_found("src/s.ts", "src/s.ts#a@1", false));
}

#[test]
fn a_file_endpoint_to_itself_is_found_with_zero_steps() {
    let got = path_of(
        &[("src/lib.ts", LIB)],
        &file("src/lib.ts"),
        &id("src/lib.ts"),
    )
    .unwrap();
    assert_eq!(got, found("src/lib.ts", "src/lib.ts", vec![]));
}

#[test]
fn a_def_does_not_reach_the_file_that_imports_it() {
    let got = path_of(
        &[("src/lib.ts", LIB), ("src/user.ts", USER)],
        &at("src/lib.ts", "b", None),
        &file("src/user.ts"),
    )
    .unwrap();
    assert_eq!(got, not_found("src/lib.ts#b@1", "src/user.ts", false));
}
