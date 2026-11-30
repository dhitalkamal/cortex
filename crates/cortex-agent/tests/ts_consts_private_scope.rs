// a non-exported top-level ts/js definition is never the target of an import,
// a barrel re-export or a namespace member access from another file;
// exported definitions are still reached exactly as before.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

fn goto(
    files: &[(&str, &str)],
    tag: &str,
    rel: &str,
    at: (&str, usize),
) -> Vec<(String, usize, usize)> {
    let (agent, root) = load(files, tag);
    let src = files.iter().find(|f| f.0 == rel).unwrap().1;
    let got = goto_at(&agent, &root, rel, src, at);
    let _ = fs::remove_dir_all(root);
    got
}

fn usages(files: &[(&str, &str)], tag: &str, rel: &str, at: (&str, usize)) -> Vec<Hit> {
    let (agent, root) = load(files, tag);
    let src = files.iter().find(|f| f.0 == rel).unwrap().1;
    let got = usages_at(&agent, &root, rel, src, at);
    let _ = fs::remove_dir_all(root);
    got
}

fn h(file: &str, p: (usize, usize), kind: Option<&'static str>) -> Hit {
    (file.to_string(), p.0, p.1, kind)
}

fn d(file: &str, p: (usize, usize)) -> (String, usize, usize) {
    (file.to_string(), p.0, p.1)
}

// case a: module not loaded (alias path), private const
const A_X: &str = "const config = 1;\nexport const y = config;\n";
const A_U: &str = "import { config } from '@/lib/config';\nexport const v = config;\n";

fn a_files() -> [(&'static str, &'static str); 2] {
    [("x.ts", A_X), ("u.ts", A_U)]
}

#[test]
fn a_unloaded_import_does_not_reach_private_const() {
    let got = goto(&a_files(), "ps_a_goto", "u.ts", ("config;", 0));
    assert!(got.iter().all(|l| l.0 != "x.ts"), "{got:?}");
}

#[test]
fn a_private_const_usages_are_only_its_own() {
    let got = usages(&a_files(), "ps_a_use", "x.ts", ("config", 0));
    assert_eq!(got, vec![h("x.ts", pos(A_X, "config;", 0), None)]);
}

// case b: barrel fallback
const B_ENV: &str = "export const BASE_URL = 'e';\n";
const B_DEV: &str = "const BASE_URL = 'd';\nexport const d = BASE_URL;\n";
const B_IDX: &str = "export { BASE_URL } from './env';\n";
const B_U: &str = "import { BASE_URL } from './cfg';\nexport const v = BASE_URL;\n";

fn b_files() -> [(&'static str, &'static str); 4] {
    [
        ("cfg/env.ts", B_ENV),
        ("cfg/dev.ts", B_DEV),
        ("cfg/index.ts", B_IDX),
        ("u.ts", B_U),
    ]
}

#[test]
fn b_barrel_goto_reaches_only_the_exported_const() {
    let got = goto(&b_files(), "ps_b_goto", "u.ts", ("BASE_URL;", 0));
    assert_eq!(got, vec![d("env.ts", pos(B_ENV, "BASE_URL", 0))]);
}

#[test]
fn b_private_const_beside_barrel_has_only_its_own_use() {
    let got = usages(&b_files(), "ps_b_use", "cfg/dev.ts", ("BASE_URL", 0));
    assert_eq!(got, vec![h("dev.ts", pos(B_DEV, "BASE_URL;", 0), None)]);
}

// case c: name exists only as a private const in the loaded target
const C_B: &str = "const X = 1;\nexport const y = X;\n";
const C_U: &str = "import { X } from './b';\nexport const v = X;\n";

fn c_files() -> [(&'static str, &'static str); 2] {
    [("b.ts", C_B), ("u.ts", C_U)]
}

#[test]
fn c_import_of_private_only_name_does_not_link() {
    let got = goto(&c_files(), "ps_c_goto", "u.ts", ("X;", 0));
    assert!(got.iter().all(|l| l.0 != "b.ts"), "{got:?}");
}

#[test]
fn c_private_const_usages_are_only_its_own() {
    let got = usages(&c_files(), "ps_c_use", "b.ts", ("X", 0));
    assert_eq!(got, vec![h("b.ts", pos(C_B, "X;", 0), None)]);
}

// case d: namespace member access
const D_B: &str = "const PRIVATE = 1;\nexport const pub = PRIVATE;\n";
const D_U: &str = "import * as ns from './b';\nexport const v = ns.PRIVATE;\n";

fn d_files() -> [(&'static str, &'static str); 2] {
    [("b.ts", D_B), ("u.ts", D_U)]
}

#[test]
fn d_namespace_access_does_not_reach_private_const() {
    let got = goto(&d_files(), "ps_d_goto", "u.ts", ("PRIVATE", 0));
    assert!(got.iter().all(|l| l.0 != "b.ts"), "{got:?}");
}

#[test]
fn d_private_const_usages_are_only_its_own() {
    let got = usages(&d_files(), "ps_d_use", "b.ts", ("PRIVATE", 0));
    assert_eq!(got, vec![h("b.ts", pos(D_B, "PRIVATE;", 0), None)]);
}

// controls e: exported shapes keep linking
const E_X: &str = "export const config = 1;\n";

#[test]
fn e_exported_const_unloaded_alias_still_links_by_name() {
    // current behavior for exported names, which must not change
    let files = [("x.ts", E_X), ("u.ts", A_U)];
    let got = goto(&files, "ps_e_alias", "u.ts", ("config;", 0));
    assert_eq!(got, vec![d("x.ts", pos(E_X, "config", 0))]);
}

const E_U: &str = "import { config } from './x';\nexport const v = config;\n";

#[test]
fn e_exported_const_import_goto_lands_on_it() {
    let files = [("x.ts", E_X), ("u.ts", E_U)];
    let got = goto(&files, "ps_e_goto", "u.ts", ("config;", 0));
    assert_eq!(got, vec![d("x.ts", pos(E_X, "config", 0))]);
}

#[test]
fn e_exported_const_usages_list_importer() {
    let files = [("x.ts", E_X), ("u.ts", E_U)];
    let got = usages(&files, "ps_e_use", "x.ts", ("config", 0));
    assert_eq!(
        got,
        vec![
            h("u.ts", pos(E_U, "config", 0), Some("import")),
            h("u.ts", pos(E_U, "config;", 0), None),
        ]
    );
}

const E_DEV: &str = "const BASE_URL = 'd';\nexport const d = BASE_URL;\n";

#[test]
fn e_barrel_with_exported_sibling_links_to_env_only() {
    let files = [
        ("cfg/env.ts", B_ENV),
        ("cfg/dev.ts", E_DEV),
        ("cfg/index.ts", B_IDX),
        ("u.ts", B_U),
    ];
    let (agent, root) = load(&files, "ps_e_barrel");
    let got = usages_at(&agent, &root, "cfg/env.ts", B_ENV, ("BASE_URL", 0));
    let _ = fs::remove_dir_all(root);
    assert!(got.iter().any(|l| l.0 == "u.ts"), "{got:?}");
}

const E_NS_B: &str = "export const PUBLIC = 1;\n";
const E_NS_U: &str = "import * as ns from './b';\nexport const v = ns.PUBLIC;\n";

#[test]
fn e_namespace_access_to_exported_const_links() {
    let files = [("b.ts", E_NS_B), ("u.ts", E_NS_U)];
    let got = goto(&files, "ps_e_ns", "u.ts", ("PUBLIC", 0));
    assert_eq!(got, vec![d("b.ts", pos(E_NS_B, "PUBLIC", 0))]);
}

// f: same unloaded-module shape as (a) with a non-exported function
const F_X: &str = "function config() {}\nexport const y = config;\n";

#[test]
fn f_unloaded_import_does_not_reach_private_function() {
    let files = [("x.ts", F_X), ("u.ts", A_U)];
    let got = goto(&files, "ps_f_goto", "u.ts", ("config;", 0));
    assert!(got.iter().all(|l| l.0 != "x.ts"), "{got:?}");
}

#[test]
fn f_private_function_usages_are_only_its_own() {
    let files = [("x.ts", F_X), ("u.ts", A_U)];
    let got = usages(&files, "ps_f_use", "x.ts", ("config", 0));
    assert_eq!(got, vec![h("x.ts", pos(F_X, "config;", 0), None)]);
}
