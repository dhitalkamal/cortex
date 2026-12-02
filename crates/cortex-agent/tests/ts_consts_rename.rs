// ts/js module-level consts: rename across files, aliased imports kept, and
// the edit report listing changed files.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const RN_CLIENT: &str = "export const atsClient = make();\n\
export const LIMIT = 20;\n";

const RN_USE: &str = "import { atsClient, LIMIT } from \"./client\";\n\
export function load() {\n\
return atsClient.get(\"/x\", { size: LIMIT });\n\
}\n";

const RN_ALIAS: &str = "import { LIMIT as L } from \"./client\";\n\
export function twice() {\n\
return L * 2;\n\
}\n";

const RN_LOCAL: &str = "export function f() {\n\
const LIMIT = 5;\n\
const atsClient = 1;\n\
return LIMIT + atsClient;\n\
}\n";

// renames `name` asked at the declaration (client.ts) or at a use (use.ts),
// returns the texts of client, use, alias, local after the rename
fn rename_exported(tag: &str, at_decl: bool, name: &str, new: &str) -> [String; 4] {
    let files = [
        ("src/client.ts", RN_CLIENT),
        ("src/use.ts", RN_USE),
        ("src/alias.ts", RN_ALIAS),
        ("src/local.ts", RN_LOCAL),
    ];
    let (mut agent, root) = load(&files, tag);
    let ids = ["client", "use", "alias", "local"].map(|f| {
        agent
            .id_of(root.join(format!("src/{f}.ts")).to_str().unwrap())
            .unwrap()
    });
    let (file, byte) = if at_decl {
        (ids[0], RN_CLIENT.find(name).unwrap())
    } else {
        let marker = if name == "LIMIT" {
            "size: LIMIT"
        } else {
            "atsClient.get"
        };
        let skip = marker.find(name).unwrap();
        (ids[1], RN_USE.find(marker).unwrap() + skip)
    };
    let report = agent.rename(file, byte, new);
    let out = ids.map(|id| agent.source(id));
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    out
}

fn check_limit(tag: &str, at_decl: bool) {
    let [client, use_, alias, local] = rename_exported(tag, at_decl, "LIMIT", "MAX");
    assert_eq!(
        client,
        "export const atsClient = make();\nexport const MAX = 20;\n"
    );
    assert_eq!(
        use_,
        "import { atsClient, MAX } from \"./client\";\nexport function load() {\nreturn atsClient.get(\"/x\", { size: MAX });\n}\n"
    );
    assert_eq!(
        alias,
        "import { MAX as L } from \"./client\";\nexport function twice() {\nreturn L * 2;\n}\n"
    );
    assert_eq!(local, RN_LOCAL);
}

fn check_client(tag: &str, at_decl: bool) {
    let [client, use_, alias, local] = rename_exported(tag, at_decl, "atsClient", "http");
    assert_eq!(
        client,
        "export const http = make();\nexport const LIMIT = 20;\n"
    );
    assert_eq!(
        use_,
        "import { http, LIMIT } from \"./client\";\nexport function load() {\nreturn http.get(\"/x\", { size: LIMIT });\n}\n"
    );
    assert_eq!(alias, RN_ALIAS);
    assert_eq!(local, RN_LOCAL);
}

#[test]
fn rename_value_const_at_declaration_spans_files_keeps_alias_and_local() {
    check_limit("rn_limit_decl", true);
}

#[test]
fn rename_value_const_at_use_spans_files_keeps_alias_and_local() {
    check_limit("rn_limit_use", false);
}

#[test]
fn rename_receiver_const_at_declaration_spans_files_and_skips_local() {
    check_client("rn_client_decl", true);
}

#[test]
fn rename_receiver_const_at_use_spans_files_and_skips_local() {
    check_client("rn_client_use", false);
}

// (sorted base names of changed_files, occurrences) of a rename asked at the
// declaration in client.ts
fn rename_report(tag: &str, name: &str, new: &str) -> (Vec<String>, usize) {
    let files = [
        ("src/client.ts", RN_CLIENT),
        ("src/use.ts", RN_USE),
        ("src/alias.ts", RN_ALIAS),
        ("src/local.ts", RN_LOCAL),
    ];
    let (mut agent, root) = load(&files, tag);
    let client = agent
        .id_of(root.join("src/client.ts").to_str().unwrap())
        .unwrap();
    let report = agent.rename(client, RN_CLIENT.find(name).unwrap(), new);
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    let mut names: Vec<String> = report
        .changed_files
        .iter()
        .map(|p| p.rsplit('/').next().unwrap().to_string())
        .collect();
    names.sort();
    (names, report.occurrences)
}

#[test]
fn rename_value_const_report_lists_every_changed_file_including_aliased() {
    let (names, occurrences) = rename_report("rn_rep_limit", "LIMIT", "MAX");
    assert_eq!(names, ["alias.ts", "client.ts", "use.ts"]);
    assert_eq!(occurrences, 4);
}

#[test]
fn rename_receiver_const_report_lists_only_changed_files() {
    let (names, occurrences) = rename_report("rn_rep_client", "atsClient", "http");
    assert_eq!(names, ["client.ts", "use.ts"]);
    assert_eq!(occurrences, 3);
}

// renames the first occurrence of `marker` offset by `skip` in `files[at]`,
// returns every file's text after the rename, in input order
fn rename_texts(
    tag: &str,
    files: &[(&str, &str)],
    at: usize,
    marker: &str,
    skip: usize,
    new: &str,
) -> Vec<String> {
    let (mut agent, root) = load(files, tag);
    let ids: Vec<_> = files
        .iter()
        .map(|(p, _)| agent.id_of(root.join(p).to_str().unwrap()).unwrap())
        .collect();
    let byte = files[at].1.find(marker).unwrap() + skip;
    let report = agent.rename(ids[at], byte, new);
    let out = ids.iter().map(|&id| agent.source(id)).collect();
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    out
}

fn check_shorthand_destructuring(tag: &str, ext: &str) {
    let m = format!("src/m.{ext}");
    let u = format!("src/u.{ext}");
    let m_src = "declare const obj: any;\nexport const { a, b: renamed } = obj;\n";
    let u_src = "import { a } from './m';\na.go();\n";
    let files = [(m.as_str(), m_src), (u.as_str(), u_src)];
    let out = rename_texts(tag, &files, 0, "{ a", 2, "x");
    assert_eq!(
        out[0],
        "declare const obj: any;\nexport const { a: x, b: renamed } = obj;\n"
    );
    assert_eq!(out[1], "import { x } from './m';\nx.go();\n");
}

#[test]
fn rename_shorthand_destructuring_binding_keeps_property_name_ts() {
    check_shorthand_destructuring("rn_short_destr_ts", "ts");
}

#[test]
fn rename_shorthand_destructuring_binding_keeps_property_name_js() {
    check_shorthand_destructuring("rn_short_destr_js", "js");
}

#[test]
fn rename_shorthand_object_literal_property_keeps_key() {
    let c_src = "export const LIMIT = 20;\n";
    let u_src = "import { LIMIT } from './c';\nexport const cfg = { LIMIT };\n";
    let files = [("src/c.ts", c_src), ("src/u.ts", u_src)];
    let out = rename_texts("rn_short_literal", &files, 0, "LIMIT", 0, "MAX");
    assert_eq!(out[0], "export const MAX = 20;\n");
    assert_eq!(
        out[1],
        "import { MAX } from './c';\nexport const cfg = { LIMIT: MAX };\n"
    );
}

#[test]
fn rename_non_shorthand_destructuring_changes_only_the_bound_name() {
    let m_src = "declare const obj: any;\nexport const { b: renamed } = obj;\n";
    let files = [("src/m.ts", m_src)];
    let out = rename_texts("rn_short_control", &files, 0, "renamed", 0, "r2");
    assert_eq!(
        out[0],
        "declare const obj: any;\nexport const { b: r2 } = obj;\n"
    );
}
