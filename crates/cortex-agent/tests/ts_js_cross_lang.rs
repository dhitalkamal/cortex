// task 1b: imports linked across .ts/.tsx and .js/.jsx; red tests moved out of task 1
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const CLIENT: &str = "export const atsClient = make();\nexport const LIMIT = 20;\n";

const USE: &str = "import { atsClient, LIMIT } from \"./client\";\n\
export function load() {\n\
  return atsClient.get(\"/x\", { size: LIMIT });\n\
}\n";

fn hit(file: &str, p: (usize, usize), kind: Option<&'static str>) -> Hit {
    (file.to_string(), p.0, p.1, kind)
}

// usages of `name` asked at its declaration in client.<ce>, importer use.<ue>
fn cross(ce: &str, ue: &str, tag: &str, name: &str) -> Vec<Hit> {
    let (c, u) = (format!("src/client.{ce}"), format!("src/use.{ue}"));
    let (agent, root) = load(&[(c.as_str(), CLIENT), (u.as_str(), USE)], tag);
    let got = usages_at(&agent, &root, &c, CLIENT, (name, 0));
    let _ = fs::remove_dir_all(root);
    got
}

fn want_member(ue: &str) -> Vec<Hit> {
    let f = format!("use.{ue}");
    vec![
        hit(&f, pos(USE, "atsClient", 0), Some("import")),
        hit(&f, pos(USE, "atsClient", 1), None),
    ]
}

fn want_value(ue: &str) -> Vec<Hit> {
    let f = format!("use.{ue}");
    vec![
        hit(&f, pos(USE, "LIMIT", 0), Some("import")),
        hit(&f, pos(USE, "LIMIT", 1), None),
    ]
}

fn goto_use(ce: &str, ue: &str, tag: &str, at: (&str, usize)) -> Vec<(String, usize, usize)> {
    let (c, u) = (format!("src/client.{ce}"), format!("src/use.{ue}"));
    let (agent, root) = load(&[(c.as_str(), CLIENT), (u.as_str(), USE)], tag);
    let got = goto_at(&agent, &root, &u, USE, at);
    let _ = fs::remove_dir_all(root);
    got
}

fn decl(ce: &str, name: &str) -> Vec<(String, usize, usize)> {
    let p = pos(CLIENT, name, 0);
    vec![(format!("client.{ce}"), p.0, p.1)]
}

type Edges = (Vec<String>, Vec<String>);

fn deps(ce: &str, ue: &str, tag: &str) -> (Edges, Edges) {
    let (c, u) = (format!("src/client.{ce}"), format!("src/use.{ue}"));
    let (agent, root) = load(&[(c.as_str(), CLIENT), (u.as_str(), USE)], tag);
    let r = root.to_str().unwrap().to_string();
    let strip =
        |v: Vec<String>| -> Vec<String> { v.into_iter().map(|p| p.replace(&r, "")).collect() };
    let du = agent.dependencies(agent.id_of(root.join(&u).to_str().unwrap()).unwrap());
    let dc = agent.dependencies(agent.id_of(root.join(&c).to_str().unwrap()).unwrap());
    let got = (
        (strip(du.depends_on), strip(du.depended_by)),
        (strip(dc.depends_on), strip(dc.depended_by)),
    );
    let _ = fs::remove_dir_all(root);
    got
}

#[test]
fn js_importer_of_a_ts_client_lists_member_and_value_uses() {
    assert_eq!(
        cross("ts", "js", "jsl_mx_a", "atsClient"),
        want_member("js")
    );
    assert_eq!(cross("ts", "js", "jsl_mx_b", "LIMIT"), want_value("js"));
}

#[test]
fn ts_importer_of_a_js_client_lists_member_and_value_uses() {
    assert_eq!(
        cross("js", "ts", "jsl_mx_c", "atsClient"),
        want_member("ts")
    );
    assert_eq!(cross("js", "ts", "jsl_mx_d", "LIMIT"), want_value("ts"));
}

#[test]
fn js_importer_of_a_ts_client_gets_goto_and_dependency() {
    assert_eq!(
        goto_use("ts", "js", "jsl_mx_e", ("LIMIT", 1)),
        decl("ts", "LIMIT")
    );
    let ((on, _), (_, c_by)) = deps("ts", "js", "jsl_mx_f");
    assert_eq!(on, vec!["/src/client.ts".to_string()]);
    assert_eq!(c_by, vec!["/src/use.js".to_string()]);
}

#[test]
fn jsx_importer_of_a_tsx_client_lists_uses_and_goto() {
    assert_eq!(
        cross("tsx", "jsx", "jsl_mx_g", "atsClient"),
        want_member("jsx")
    );
    assert_eq!(
        goto_use("tsx", "jsx", "jsl_mx_h", ("LIMIT", 1)),
        decl("tsx", "LIMIT")
    );
}

#[test]
fn tsx_importer_of_a_js_client_lists_uses_and_goto() {
    assert_eq!(cross("js", "tsx", "jsl_mx_i", "LIMIT"), want_value("tsx"));
    assert_eq!(
        goto_use("js", "tsx", "jsl_mx_j", ("atsClient", 1)),
        decl("js", "atsClient")
    );
}

#[test]
fn rename_of_a_ts_export_rewrites_the_js_importer() {
    let files = [("src/client.ts", CLIENT), ("src/use.js", USE)];
    let (mut agent, root) = load(&files, "jsl_rn_a");
    let id = |f: &str| agent.id_of(root.join(f).to_str().unwrap()).unwrap();
    let (cid, uid) = (id("src/client.ts"), id("src/use.js"));
    let report = agent.rename(cid, CLIENT.find("atsClient").unwrap(), "http");
    let out = (agent.source(cid), agent.source(uid));
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    assert_eq!(out.0, CLIENT.replace("atsClient", "http"));
    assert_eq!(out.1, USE.replace("atsClient", "http"));
}
