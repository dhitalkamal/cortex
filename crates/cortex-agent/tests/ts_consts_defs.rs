// ts/js module-level consts: which top-level declarations become outline
// definitions and of which kind; locals and block scope are never defs.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const SRC: &str = "import axios from 'axios';\n\
export const atsClient = axios.create({ baseURL: '/ats' });\n\
export const LIMIT = 20;\n\
export const STAGES = new Set(['a', 'b']);\n\
export const run = () => 1;\n";

fn check_const(tag: &str, name: &str, line: usize) {
    let (agent, root) = load(&[("a.ts", SRC)], tag);
    let got = defs_named(&agent, name);
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![("constant".to_string(), line)], "{name}");
}

#[test]
fn call_valued_export_const_is_one_const_def() {
    check_const("call", "atsClient", 2);
}

#[test]
fn number_literal_export_const_is_one_const_def() {
    check_const("num", "LIMIT", 3);
}

#[test]
fn new_expression_export_const_is_one_const_def() {
    check_const("new", "STAGES", 4);
}

#[test]
fn function_valued_export_const_stays_a_single_def() {
    let (agent, root) = load(&[("a.ts", SRC)], "fnval");
    let got = defs_named(&agent, "run");
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![("function".to_string(), 5)]);
}

// js, jsx and tsx: the jsx grammars tag every capitalized declarator as a
// function, so constants there must still be exactly one constant def.
const MIXED: &str = "export const client = make();\n\
export const LIMIT = 20;\n\
export const Config = { a: 1 };\n\
export const Button = () => null;\n";

// (name, kind, line) of the four declarations in MIXED, in outline order per name
fn mixed_defs(ext: &str, tag: &str) -> Vec<(String, Vec<(String, usize)>)> {
    let (agent, root) = load(&[(&format!("m.{ext}"), MIXED)], tag);
    let got = ["client", "LIMIT", "Config", "Button"]
        .iter()
        .map(|n| (n.to_string(), defs_named(&agent, n)))
        .collect();
    let _ = fs::remove_dir_all(root);
    got
}

fn mixed_expected() -> Vec<(String, Vec<(String, usize)>)> {
    let one = |n: &str, k: &str, l: usize| (n.to_string(), vec![(k.to_string(), l)]);
    vec![
        one("client", "constant", 1),
        one("LIMIT", "constant", 2),
        one("Config", "constant", 3),
        one("Button", "function", 4),
    ]
}

#[test]
fn js_consts_are_one_const_def_and_capitalized_arrow_is_a_function() {
    assert_eq!(mixed_defs("js", "mixed_js"), mixed_expected());
}

#[test]
fn jsx_consts_are_one_const_def_and_capitalized_arrow_is_a_function() {
    assert_eq!(mixed_defs("jsx", "mixed_jsx"), mixed_expected());
}

#[test]
fn tsx_consts_are_one_const_def_and_capitalized_arrow_is_a_function() {
    assert_eq!(mixed_defs("tsx", "mixed_tsx"), mixed_expected());
}

#[test]
fn capitalized_function_expression_const_in_js_stays_a_function() {
    let (agent, root) = load(
        &[("f.js", "export const Panel = function () { return 1; };\n")],
        "fexpr_js",
    );
    let got = defs_named(&agent, "Panel");
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![("function".to_string(), 1)]);
}

#[test]
fn function_local_const_is_not_an_outline_def() {
    let (agent, root) = load_local("loc_outline");
    let got: Vec<_> = agent
        .outline()
        .into_iter()
        .filter(|d| d.name == "LIMIT")
        .map(|d| {
            (
                d.kind,
                d.location.path.rsplit('/').next().unwrap().to_string(),
            )
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![("constant".to_string(), "client.ts".to_string())]);
}

#[test]
fn non_exported_const_is_an_outline_def_in_its_own_file() {
    let (agent, root) = load(&[("src/a.ts", SAME)], "ne_outline");
    let got = defs_named(&agent, "BASE");
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![("constant".to_string(), 1)]);
}

#[test]
fn block_scoped_consts_are_not_outline_defs() {
    let (agent, root) = load_block("blk_outline");
    let got: Vec<_> = agent
        .outline()
        .into_iter()
        .filter(|d| d.name == "LIMIT")
        .map(|d| d.location.path.rsplit('/').next().unwrap().to_string())
        .collect();
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec!["client.ts".to_string()]);
}

const LV: &str = "export let l1 = 3;\n\
export var v1 = 4;\n\
let l2 = 5;\n\
var v2 = 6;\n\
export var f1 = () => 1;\n\
let f2 = function () { return 1; };\n";

fn outline_in(files: &[(&str, &str)], tag: &str, names: &[&str]) -> Vec<Vec<(String, usize)>> {
    let (agent, root) = load(files, tag);
    let got = names.iter().map(|n| defs_named(&agent, n)).collect();
    let _ = fs::remove_dir_all(root);
    got
}

fn one_const(line: usize) -> Vec<(String, usize)> {
    vec![("constant".to_string(), line)]
}

#[test]
fn top_level_let_and_var_values_are_one_const_def_each() {
    let names = ["l1", "v1", "l2", "v2"];
    let got = outline_in(&[("a.ts", LV)], "lv_vals", &names);
    let want = vec![one_const(1), one_const(2), one_const(3), one_const(4)];
    assert_eq!(got, want);
}

#[test]
fn top_level_let_and_var_function_values_stay_function_defs() {
    let got = outline_in(&[("a.ts", LV)], "lv_fns", &["f1", "f2"]);
    assert_eq!(got.len(), 2);
    for (d, line) in got.iter().zip([5, 6]) {
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0], ("function".to_string(), line));
    }
}

const DS: &str = "const obj = { a: 1, b: 2, c: 3 };\n\
export const { a, b: renamed } = obj;\n\
export const [x, , y] = [1, 2, 3];\n\
const { c } = obj;\n";

#[test]
fn exported_object_destructuring_defines_each_bound_name() {
    let got = outline_in(&[("a.ts", DS)], "ds_obj", &["a", "renamed", "b"]);
    assert_eq!(got, vec![one_const(2), one_const(2), vec![]]);
}

#[test]
fn exported_array_destructuring_defines_x_and_y() {
    let got = outline_in(&[("a.ts", DS)], "ds_arr", &["x", "y"]);
    assert_eq!(got, vec![one_const(3), one_const(3)]);
}

#[test]
fn non_exported_destructuring_defines_its_name() {
    let got = outline_in(&[("a.ts", DS)], "ds_priv", &["c"]);
    assert_eq!(got, vec![one_const(4)]);
}

#[test]
fn destructuring_and_let_var_inside_functions_stay_locals() {
    let src = "export function f(o: any) {\n\
  const { p } = o;\n\
  let q = 1;\n\
  var r = 2;\n\
  const [s] = o;\n\
  return p + q + r + s;\n\
}\n";
    let got = outline_in(&[("a.ts", src)], "locals", &["f", "p", "q", "r", "s"]);
    assert_eq!(got[0], vec![("function".to_string(), 1)]);
    assert_eq!(got[1..], [vec![], vec![], vec![], vec![]]);
}

#[test]
fn js_top_level_let_var_and_destructuring_are_const_defs() {
    let src = "export let l = 1;\n\
var v = 2;\n\
export const { a, b: renamed } = obj;\n";
    let got = outline_in(&[("a.js", src)], "js_all", &["l", "v", "a", "renamed", "b"]);
    let want = vec![
        one_const(1),
        one_const(2),
        one_const(3),
        one_const(3),
        vec![],
    ];
    assert_eq!(got, want);
}
