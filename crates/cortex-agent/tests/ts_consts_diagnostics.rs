// ts/js module-level consts: unused reporting, exported names never reported,
// and the public flag in the outline.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

fn diag_messages(tag: &str) -> Vec<String> {
    let (agent, root) = load(&[("src/a.ts", SAME)], tag);
    let got = agent.diagnostics().into_iter().map(|d| d.message).collect();
    let _ = fs::remove_dir_all(root);
    got
}

#[test]
fn unused_non_exported_function_is_reported_today() {
    let got = diag_messages("diag_fn");
    assert!(
        got.contains(&"unused function `unusedFn`".to_string()),
        "{got:?}"
    );
}

#[test]
fn unused_exported_const_is_not_reported() {
    assert_public_defs("src/a.ts", SAME, "diag_exp_a", &["UNUSED_EXPORTED"]);
    let got = diag_messages("diag_exp");
    assert!(
        !got.iter().any(|m| m.contains("UNUSED_EXPORTED")),
        "{got:?}"
    );
}

#[test]
fn unused_non_exported_const_is_reported_like_an_unused_function() {
    let got = diag_messages("diag_local");
    assert!(
        got.contains(&"unused constant `UNUSED_LOCAL`".to_string()),
        "{got:?}"
    );
}

#[test]
fn used_non_exported_const_is_not_reported() {
    let got = diag_messages("diag_used");
    assert!(!got.iter().any(|m| m.contains("`BASE`")), "{got:?}");
}

// exported names are public API: never reported unused, whatever the binding form
fn diags_for(file: &str, src: &str, tag: &str) -> Vec<String> {
    let (agent, root) = load(&[(file, src)], tag);
    let got = agent.diagnostics().into_iter().map(|d| d.message).collect();
    let _ = fs::remove_dir_all(root);
    got
}

// the names must be public outline defs, so "no diagnostic" cannot pass vacuously
fn assert_public_defs(file: &str, src: &str, tag: &str, names: &[&str]) {
    let (agent, root) = load(&[(file, src)], tag);
    let outline = agent.outline();
    let _ = fs::remove_dir_all(root);
    for n in names {
        let hit = outline.iter().any(|d| d.name == *n && d.public);
        assert!(hit, "{n} is not a public def");
    }
}

fn assert_none_mention(got: &[String], names: &[&str]) {
    for n in names {
        let tick = format!("`{n}`");
        assert!(!got.iter().any(|m| m.contains(&tick)), "{n}: {got:?}");
    }
}

const ROUTE: &str = "export const { GET, b: POST } = make();\n";

#[test]
fn unused_exported_object_destructuring_is_not_reported() {
    assert_public_defs("a.ts", ROUTE, "xd_obj_ts_a", &["GET", "POST"]);
    let got = diags_for("a.ts", ROUTE, "xd_obj_ts");
    assert_none_mention(&got, &["GET", "POST"]);
}

#[test]
fn unused_exported_object_destructuring_is_not_reported_in_tsx() {
    assert_public_defs("a.tsx", ROUTE, "xd_obj_tsx_a", &["GET", "POST"]);
    let got = diags_for("a.tsx", ROUTE, "xd_obj_tsx");
    assert_none_mention(&got, &["GET", "POST"]);
}

#[test]
fn unused_exported_object_destructuring_is_not_reported_in_js() {
    assert_public_defs("a.js", ROUTE, "xd_obj_js_a", &["GET", "POST"]);
    let got = diags_for("a.js", ROUTE, "xd_obj_js");
    assert_none_mention(&got, &["GET", "POST"]);
}

#[test]
fn unused_exported_array_destructuring_is_not_reported() {
    let src = "export const [first, second] = pair();\n";
    assert_public_defs("a.ts", src, "xd_arr_a", &["first", "second"]);
    let got = diags_for("a.ts", src, "xd_arr");
    assert_none_mention(&got, &["first", "second"]);
}

#[test]
fn unused_exported_let_and_var_are_not_reported() {
    let src = "export let L = 1;\nexport var V = 2;\n";
    assert_public_defs("a.ts", src, "xd_lv_a", &["L", "V"]);
    let got = diags_for("a.ts", src, "xd_lv");
    assert_none_mention(&got, &["L", "V"]);
}

#[test]
fn unused_non_exported_destructured_let_and_var_are_reported() {
    let src = "const { unusedA } = make();\nlet unusedL = 1;\nvar unusedV = 2;\n";
    let got = diags_for("a.ts", src, "xd_ctrl");
    for n in ["unusedA", "unusedL", "unusedV"] {
        let want = format!("unused constant `{n}`");
        assert!(got.contains(&want), "{got:?}");
    }
}

#[test]
fn exported_destructured_names_are_public_in_the_outline() {
    let (agent, root) = load(&[("a.ts", ROUTE)], "xd_public");
    let got: Vec<_> = agent
        .outline()
        .into_iter()
        .filter(|d| d.name == "GET" || d.name == "POST")
        .map(|d| (d.name, d.public))
        .collect();
    let _ = fs::remove_dir_all(root);
    let mut got = got;
    got.sort();
    let want = vec![("GET".to_string(), true), ("POST".to_string(), true)];
    assert_eq!(got, want);
}
