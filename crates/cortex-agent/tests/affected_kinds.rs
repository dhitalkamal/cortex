// affected: which edge kinds are walked backwards (calls, references, imports,
// inherits), never contains, and what a file target means.
#[path = "common/affected.rs"]
mod af;

use af::{affected_of, at, empty, file, func, group, id, node, result};

const OPTS_TS: &str = "export interface Opts {\n  n: number;\n}\nexport function make(o: Opts): number {\n  return o.n;\n}\n";
const HERITAGE: &str =
    "export class Base {}\nexport class Mid extends Base {}\nexport class Leaf extends Mid {}\n";
const X_TS: &str = "export const a = 1;\n";
const USER: &str = "import { a } from \"./x\";\nexport const n = a;\n";
const BARE: &str = "export function load() {\n  return import(\"./x\");\n}\n";
const LIB: &str = "export function target() {}\n";
const TOP_LEVEL: &str =
    "import { target } from \"./lib\";\nexport function use1() {\n  target();\n}\ntarget();\n";
const BOX: &str = "export class Box {\n  open() {}\n}\n";

#[test]
fn a_non_call_use_makes_the_user_a_dependent() {
    let got = affected_of(&[("src/o.ts", OPTS_TS)], &at("src/o.ts", "Opts", None)).unwrap();
    let make = func("src/o.ts#make@4", 1, "references", ("src/o.ts", 4, 25));
    assert_eq!(
        got,
        result("src/o.ts#Opts@1", vec![group("src/o.ts", vec![make])], 0, 0)
    );
}

#[test]
fn an_importer_is_listed_as_a_file_node_under_its_own_path() {
    let got = affected_of(
        &[("src/x.ts", X_TS), ("src/user.ts", USER)],
        &id("src/x.ts#a@1"),
    )
    .unwrap();
    // the file also references a on line 2, but the import sorts first
    let user = node(
        "src/user.ts",
        "file",
        1,
        "imports",
        "exact",
        ("src/user.ts", 1, 10),
    );
    assert_eq!(
        got,
        result("src/x.ts#a@1", vec![group("src/user.ts", vec![user])], 0, 0)
    );
}

#[test]
fn a_file_with_top_level_calls_is_a_file_node_next_to_its_defs() {
    let got = affected_of(
        &[("src/lib.ts", LIB), ("src/app.ts", TOP_LEVEL)],
        &id("src/lib.ts#target@1"),
    )
    .unwrap();
    // calls sorts before imports, so the file's first hop is the top-level call
    let app = node(
        "src/app.ts",
        "file",
        1,
        "calls",
        "exact",
        ("src/app.ts", 5, 1),
    );
    let use1 = func("src/app.ts#use1@2", 1, "calls", ("src/app.ts", 3, 3));
    assert_eq!(
        got,
        result(
            "src/lib.ts#target@1",
            vec![group("src/app.ts", vec![app, use1])],
            0,
            0
        )
    );
}

#[test]
fn subtypes_are_dependents_through_inherits_transitively() {
    let got = affected_of(&[("src/h.ts", HERITAGE)], &at("src/h.ts", "Base", None)).unwrap();
    // each subtype also references its parent; inherits sorts first
    let mid = node(
        "src/h.ts#Mid@2",
        "class",
        1,
        "inherits",
        "exact",
        ("src/h.ts", 2, 26),
    );
    let leaf = node(
        "src/h.ts#Leaf@3",
        "class",
        2,
        "inherits",
        "exact",
        ("src/h.ts", 3, 27),
    );
    assert_eq!(
        got,
        result(
            "src/h.ts#Base@1",
            vec![group("src/h.ts", vec![mid, leaf])],
            0,
            0
        )
    );
}

#[test]
fn contains_edges_are_never_walked() {
    // the file contains Box and Box contains open, yet neither depends on them
    let files = [("src/box.ts", BOX)];
    assert_eq!(
        affected_of(&files, &at("src/box.ts", "open", None)).unwrap(),
        empty("src/box.ts#open@2")
    );
    assert_eq!(
        affected_of(&files, &at("src/box.ts", "Box", None)).unwrap(),
        empty("src/box.ts#Box@1")
    );
}

#[test]
fn a_file_target_lists_the_files_that_import_it_as_a_whole() {
    let files = [
        ("src/x.ts", X_TS),
        ("src/bare.ts", BARE),
        ("src/user.ts", USER),
    ];
    let got = affected_of(&files, &file("src/x.ts")).unwrap();
    // bare.ts imports the file itself; user.ts imports the def a, which is
    // an edge to a def, not to the file node
    let bare = node(
        "src/bare.ts",
        "file",
        1,
        "imports",
        "exact",
        ("src/bare.ts", 2, 17),
    );
    assert_eq!(
        got,
        result("src/x.ts", vec![group("src/bare.ts", vec![bare])], 0, 0)
    );
}
