// explain: possible (name-only member) edges are left out by default, counted
// in possible_hidden, always reflected in the breakdown, labelled when asked for.
#[path = "common/explain.rs"]
mod ex;

use ex::{breakdown, func, group, id, link, open_all, opts};

const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";

#[test]
fn possible_uses_are_hidden_by_default_and_counted() {
    let agent = open_all(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let got = agent
        .explain(None, &id("src/app.ts#go@2"), &opts(false, None))
        .unwrap();
    assert_eq!(
        got.uses,
        vec![func("src/lib.ts#mk@4", "calls", ("src/app.ts", 4, 3))]
    );
    assert_eq!(got.possible_hidden, 1);
    assert_eq!(got.confidence, breakdown(0, 0, 1, 1));
}

#[test]
fn possible_uses_are_listed_and_labelled_when_included() {
    let agent = open_all(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let got = agent
        .explain(None, &id("src/app.ts#go@2"), &opts(true, None))
        .unwrap();
    assert_eq!(
        got.uses,
        vec![
            func("src/lib.ts#mk@4", "calls", ("src/app.ts", 4, 3)),
            link(
                "src/lib.ts#run@2",
                "method",
                "calls",
                "possible",
                ("src/app.ts", 3, 5)
            ),
        ]
    );
    assert_eq!(got.possible_hidden, 0);
    assert_eq!(got.confidence, breakdown(0, 0, 1, 1));
}

#[test]
fn possible_callers_are_hidden_by_default_and_listed_when_included() {
    let agent = open_all(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let off = agent
        .explain(None, &id("src/lib.ts#run@2"), &opts(false, None))
        .unwrap();
    assert!(off.used_by.is_empty());
    assert_eq!(off.possible_hidden, 1);
    assert_eq!(off.confidence, breakdown(0, 1, 0, 0));

    let on = agent
        .explain(None, &id("src/lib.ts#run@2"), &opts(true, None))
        .unwrap();
    assert_eq!(
        on.used_by,
        vec![group(
            "src/app.ts",
            1,
            vec![link(
                "src/app.ts#go@2",
                "function",
                "calls",
                "possible",
                ("src/app.ts", 3, 5)
            )]
        )]
    );
    assert_eq!(on.possible_hidden, 0);
    assert_eq!(on.confidence, breakdown(0, 1, 0, 0));
}
