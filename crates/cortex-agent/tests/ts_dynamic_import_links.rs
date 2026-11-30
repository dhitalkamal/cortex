// dynamic import bindings link to the exports of the imported file:
// `const { a, b: c } = await import("./x")` like named imports, and
// `const m = await import("./x"); m.a()` like a namespace import.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const X: &str = "export function a() { return 1; }\nexport function b() { return 2; }\n";
const DESTR: &str = "export async function f() {\n\
  const { a, b: c } = await import(\"./x\");\n\
  a();\n\
  c();\n\
}\n";
const NS: &str = "export async function f() {\n\
  const m = await import(\"./x\");\n\
  m.a();\n\
}\n";
const NEG: &str = "export async function f(n: string) {\n\
  const { a } = await import(n);\n\
  a();\n\
  const m = await import(`./${n}`);\n\
  m.a();\n\
}\n";

fn files(u: &str) -> [(&str, &str); 2] {
    [("src/x.ts", X), ("src/u.ts", u)]
}

fn goto(u: &str, tag: &str, at: (&str, usize)) -> Vec<(String, usize, usize)> {
    let (agent, root) = load(&files(u), tag);
    let got = goto_at(&agent, &root, "src/u.ts", u, at);
    let _ = fs::remove_dir_all(root);
    got
}

fn usages(u: &str, tag: &str, at: (&str, usize)) -> Vec<Hit> {
    let (agent, root) = load(&files(u), tag);
    let got = usages_at(&agent, &root, "src/x.ts", X, at);
    let _ = fs::remove_dir_all(root);
    got
}

fn h(p: (usize, usize), kind: Option<&'static str>) -> Hit {
    ("u.ts".to_string(), p.0, p.1, kind)
}

#[test]
fn goto_on_destructured_use_lands_on_export() {
    let got = goto(DESTR, "dl_g_a", ("a();", 0));
    let (l, c) = pos(X, "a()", 0);
    assert_eq!(got, vec![("x.ts".to_string(), l, c)]);
}

#[test]
fn goto_on_renamed_destructured_use_lands_on_exported_key() {
    let got = goto(DESTR, "dl_g_c", ("c();", 0));
    let (l, c) = pos(X, "b()", 0);
    assert_eq!(got, vec![("x.ts".to_string(), l, c)]);
}

#[test]
fn usages_of_export_list_destructured_binding_and_use() {
    let got = usages(DESTR, "dl_u_a", ("a()", 0));
    let want = vec![
        h(pos(DESTR, "a,", 0), Some("import")),
        h(pos(DESTR, "a();", 0), None),
    ];
    assert_eq!(got, want);
}

#[test]
fn usages_of_export_list_renamed_binding_and_use() {
    let got = usages(DESTR, "dl_u_b", ("b()", 0));
    let want = vec![
        h(pos(DESTR, "c }", 0), Some("import")),
        h(pos(DESTR, "c();", 0), None),
    ];
    assert_eq!(got, want);
}

#[test]
fn goto_on_namespace_style_member_lands_on_export() {
    let got = goto(NS, "dl_g_ns", ("a();", 0));
    let (l, c) = pos(X, "a()", 0);
    assert_eq!(got, vec![("x.ts".to_string(), l, c)]);
}

#[test]
fn usages_of_export_list_namespace_style_member_use() {
    let got = usages(NS, "dl_u_ns", ("a()", 0));
    assert!(
        got.contains(&h(pos(NS, "a();", 0), None)),
        "member use missing: {got:?}"
    );
}

#[test]
fn non_literal_specifiers_link_nothing() {
    let got = goto(NEG, "dl_neg_g1", ("a();", 0));
    assert!(got.iter().all(|l| l.0 != "x.ts"), "{got:?}");
    let got = goto(NEG, "dl_neg_g2", ("a();", 1));
    assert!(got.iter().all(|l| l.0 != "x.ts"), "{got:?}");
    let got = usages(NEG, "dl_neg_u", ("a()", 0));
    assert!(got.is_empty(), "{got:?}");
}
