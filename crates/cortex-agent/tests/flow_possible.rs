// flow: references on request, possible (name-only member) edges hidden by
// default and counted, labelled when included.
#[path = "common/flow.rs"]
mod fl;

use cortex_agent::FlowStep;
use fl::{flow, hop, id, open_all, opts, step};

const REFS: &str = "export function t() {}\nexport function u() {}\nexport function w() {\n  t();\n  const h = u;\n  return [h, u];\n}\n";
const LIB: &str = "export class K {\n  run() {}\n}\nexport function mk(): K { return new K(); }\n";
const APP: &str =
    "import { mk } from \"./lib\";\nexport function go(x: any) {\n  x.run();\n  mk();\n}\n";

fn t_step() -> FlowStep {
    step(
        "src/refs.ts#t@1",
        "function",
        Some(hop("calls", "exact", "src/refs.ts", 4, 3)),
        vec![],
    )
}

#[test]
fn references_are_excluded_by_default() {
    let agent = open_all(&[("src/refs.ts", REFS)]);
    let got = agent
        .flow(
            None,
            &id("src/refs.ts#w@3"),
            false,
            &opts(false, None, None),
        )
        .unwrap();
    let w = step("src/refs.ts#w@3", "function", None, vec![t_step()]);
    assert_eq!(got, flow(w, 2, 0, 0));
}

#[test]
fn references_are_included_on_request_with_the_first_evidence() {
    let agent = open_all(&[("src/refs.ts", REFS)]);
    let got = agent
        .flow(None, &id("src/refs.ts#w@3"), true, &opts(false, None, None))
        .unwrap();
    let u = step(
        "src/refs.ts#u@2",
        "function",
        Some(hop("references", "exact", "src/refs.ts", 5, 13)),
        vec![],
    );
    let w = step("src/refs.ts#w@3", "function", None, vec![t_step(), u]);
    assert_eq!(got, flow(w, 3, 0, 0));
}

fn go_mk() -> FlowStep {
    let k = step(
        "src/lib.ts#K@1",
        "class",
        Some(hop("calls", "exact", "src/lib.ts", 4, 38)),
        vec![],
    );
    step(
        "src/lib.ts#mk@4",
        "function",
        Some(hop("calls", "exact", "src/app.ts", 4, 3)),
        vec![k],
    )
}

#[test]
fn possible_edges_are_hidden_by_default_and_counted() {
    let agent = open_all(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let got = agent
        .flow(
            None,
            &id("src/app.ts#go@2"),
            false,
            &opts(false, None, None),
        )
        .unwrap();
    let go = step("src/app.ts#go@2", "function", None, vec![go_mk()]);
    assert_eq!(got, flow(go, 3, 0, 1));
}

#[test]
fn possible_edges_are_followed_and_labelled_when_included() {
    let agent = open_all(&[("src/lib.ts", LIB), ("src/app.ts", APP)]);
    let got = agent
        .flow(None, &id("src/app.ts#go@2"), false, &opts(true, None, None))
        .unwrap();
    let run = step(
        "src/lib.ts#run@2",
        "method",
        Some(hop("calls", "possible", "src/app.ts", 3, 5)),
        vec![],
    );
    let go = step("src/app.ts#go@2", "function", None, vec![go_mk(), run]);
    assert_eq!(got, flow(go, 4, 0, 0));
}
