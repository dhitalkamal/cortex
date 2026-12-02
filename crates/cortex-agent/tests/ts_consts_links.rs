// ts/js module-level consts: usages, dependencies and goto across and within
// files; same-named locals never link to the exported const.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const CLIENT: &str = "import axios from \"axios\";\n\
export const atsClient = axios.create({ baseURL: \"/api\" });\n\
export const LIMIT = 20;\n\
export const STAGES = new Set([\"HIRED\"]);\n";

const USE: &str = "import { atsClient, LIMIT, STAGES } from \"./client\";\n\
\n\
export function load() {\n\
  const r = atsClient.get(\"/x\", { params: { size: LIMIT } });\n\
  return STAGES.has(\"HIRED\") ? r : null;\n\
}\n";

// (path suffix, line, column, kind) of every usage of `name`, asked from client.ts
fn usages_of(tag: &str, name: &str) -> Vec<(String, usize, usize, Option<&'static str>)> {
    let (agent, root) = load(&[("src/client.ts", CLIENT), ("src/use.ts", USE)], tag);
    let client = root.join("src/client.ts");
    let file = agent.id_of(client.to_str().unwrap()).unwrap();
    let byte = CLIENT.find(&format!("const {name} ")).unwrap() + "const ".len();
    let mut got: Vec<_> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| {
            let rel = l.path.rsplit("src/").next().unwrap().to_string();
            (format!("src/{rel}"), l.line, l.column, l.kind)
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    got.sort();
    got
}

#[test]
fn member_use_of_exported_const_and_its_import_are_listed() {
    let got = usages_of("u_member", "atsClient");
    let imp = ("src/use.ts".to_string(), 1, 10, Some("import"));
    let member = ("src/use.ts".to_string(), 4, 11, None);
    assert_eq!(got, vec![imp, member]);
}

#[test]
fn plain_value_use_of_exported_const_and_its_import_are_listed() {
    let got = usages_of("u_value", "LIMIT");
    let imp = ("src/use.ts".to_string(), 1, 21, Some("import"));
    let value = ("src/use.ts".to_string(), 4, 49, None);
    assert_eq!(got, vec![imp, value]);
}

#[test]
fn member_use_of_exported_new_const_and_its_import_are_listed() {
    let got = usages_of("u_set", "STAGES");
    let imp = ("src/use.ts".to_string(), 1, 28, Some("import"));
    let member = ("src/use.ts".to_string(), 5, 8, None);
    assert_eq!(got, vec![imp, member]);
}

const CONSTS_ONLY: &str = "import { atsClient, LIMIT } from \"./client\";\n\
\n\
export const page = atsClient.get(\"/x\", { params: { size: LIMIT } });\n";

const UNRELATED: &str = "export const other = 1;\n";

// (depends_on, depended_by) of src/<name>, with the root stripped and slashes kept
fn edges_of(tag: &str, name: &str) -> (Vec<String>, Vec<String>) {
    let (agent, root) = load(
        &[
            ("src/client.ts", CLIENT),
            ("src/consts_only.ts", CONSTS_ONLY),
            ("src/unrelated.ts", UNRELATED),
        ],
        tag,
    );
    let file = agent
        .id_of(root.join("src").join(name).to_str().unwrap())
        .unwrap();
    let d = agent.dependencies(file);
    let strip = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|p| p.replace(root.to_str().unwrap(), ""))
            .collect()
    };
    let got = (strip(d.depends_on), strip(d.depended_by));
    let _ = fs::remove_dir_all(root);
    got
}

#[test]
fn file_importing_only_consts_depends_on_the_defining_file() {
    let (depends_on, depended_by) = edges_of("dep_importer", "consts_only.ts");
    assert_eq!(depends_on, vec!["/src/client.ts".to_string()]);
    assert!(depended_by.is_empty(), "{depended_by:?}");
}

#[test]
fn defining_file_lists_the_consts_only_importer_as_used_by() {
    let (depends_on, depended_by) = edges_of("dep_definer", "client.ts");
    assert_eq!(depended_by, vec!["/src/consts_only.ts".to_string()]);
    assert!(
        !depends_on.contains(&"/src/consts_only.ts".to_string()),
        "{depends_on:?}"
    );
}

#[test]
fn file_importing_nothing_from_client_is_in_no_list() {
    let (on_client, by_client) = edges_of("dep_ctrl_a", "client.ts");
    assert!(!on_client
        .iter()
        .chain(&by_client)
        .any(|p| p.ends_with("unrelated.ts")));
    let (agent, root) = load(&[("src/unrelated.ts", UNRELATED)], "dep_ctrl_o");
    let other = defs_named(&agent, "other");
    let _ = fs::remove_dir_all(root);
    assert_eq!(other, vec![("constant".to_string(), 1)]);
    let (depends_on, depended_by) = edges_of("dep_ctrl_b", "unrelated.ts");
    assert!(depends_on.is_empty(), "{depends_on:?}");
    assert!(depended_by.is_empty(), "{depended_by:?}");
}

// (path suffix, line, column) of every goto_definition result for the use at `at`
// (the first occurrence of `needle` in use.ts, plus `offset` bytes)
fn goto_from_use(tag: &str, needle: &str, offset: usize) -> Vec<(String, usize, usize)> {
    let (agent, root) = load(&[("src/client.ts", CLIENT), ("src/use.ts", USE)], tag);
    let file = agent
        .id_of(root.join("src/use.ts").to_str().unwrap())
        .unwrap();
    let byte = USE.find(needle).unwrap() + offset;
    let got = agent
        .goto_definition(file, byte)
        .into_iter()
        .map(|l| {
            let rel = l.path.rsplit("src/").next().unwrap().to_string();
            (format!("src/{rel}"), l.line, l.column)
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    got
}

fn decl(line: usize) -> Vec<(String, usize, usize)> {
    vec![("src/client.ts".to_string(), line, 14)]
}

#[test]
fn goto_on_member_receiver_lands_on_the_const_declaration() {
    assert_eq!(goto_from_use("g_member", "atsClient.get", 0), decl(2));
}

#[test]
fn goto_on_plain_value_use_lands_on_the_const_declaration() {
    assert_eq!(goto_from_use("g_value", "LIMIT }", 0), decl(3));
}

#[test]
fn goto_on_new_const_member_receiver_lands_on_the_const_declaration() {
    assert_eq!(goto_from_use("g_set", "STAGES.has", 0), decl(4));
}

#[test]
fn goto_on_import_specifiers_lands_on_the_const_declarations() {
    assert_eq!(goto_from_use("g_imp_a", "atsClient,", 0), decl(2));
    assert_eq!(goto_from_use("g_imp_l", "LIMIT,", 0), decl(3));
    assert_eq!(goto_from_use("g_imp_s", "STAGES }", 0), decl(4));
}

const TSX_CLIENT: &str = "export const api = make();\n";

const TSX_USE: &str = "import { api } from \"./client\";\n\
\n\
export function load() {\n\
  return api.get(\"/x\");\n\
}\n";

#[test]
fn tsx_defining_file_lists_member_use_and_import_in_importer() {
    let (agent, root) = load(
        &[("src/client.tsx", TSX_CLIENT), ("src/use.tsx", TSX_USE)],
        "tsx_xfile",
    );
    let file = agent
        .id_of(root.join("src/client.tsx").to_str().unwrap())
        .unwrap();
    let byte = TSX_CLIENT.find("api").unwrap();
    let mut got: Vec<_> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| {
            (
                l.path.rsplit("src/").next().unwrap().to_string(),
                l.line,
                l.column,
                l.kind,
            )
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    got.sort();
    let imp = ("use.tsx".to_string(), 1, 10, Some("import"));
    let member = ("use.tsx".to_string(), 4, 8, None);
    assert_eq!(got, vec![imp, member]);
}

#[test]
fn exported_const_usages_never_include_same_named_locals() {
    let (agent, root) = load_local("loc_usages");
    let file = agent
        .id_of(root.join("src/client.ts").to_str().unwrap())
        .unwrap();
    let byte = LOC_CLIENT.find("LIMIT").unwrap();
    let mut got: Vec<_> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| {
            (
                l.path.rsplit('/').next().unwrap().to_string(),
                l.line,
                l.kind,
            )
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    got.sort();
    let imp = ("use.ts".to_string(), 1, Some("import"));
    let value = ("use.ts".to_string(), 2, None);
    assert_eq!(got, vec![imp, value]);
}

// goto from the first occurrence of `needle` in local.ts: (file, line, column)
fn goto_in_local(tag: &str, needle: &str) -> Vec<(String, usize, usize)> {
    let (agent, root) = load_local(tag);
    let file = agent
        .id_of(root.join("src/local.ts").to_str().unwrap())
        .unwrap();
    let byte = LOC_LOCAL.find(needle).unwrap();
    let got = agent
        .goto_definition(file, byte)
        .into_iter()
        .map(|l| {
            (
                l.path.rsplit('/').next().unwrap().to_string(),
                l.line,
                l.column,
            )
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    got
}

// (local.ts, line, column of the name) for the local declared on `line`
fn local_decl(line: usize) -> Vec<(String, usize, usize)> {
    let text = LOC_LOCAL.lines().nth(line - 1).unwrap();
    vec![(
        "local.ts".to_string(),
        line,
        text.find("LIMIT").unwrap() + 1,
    )]
}

#[test]
fn goto_from_use_in_function_lands_on_that_functions_local() {
    assert_eq!(goto_in_local("loc_goto_f", "LIMIT * 2"), local_decl(2));
}

#[test]
fn goto_from_use_in_arrow_body_lands_on_that_arrows_local() {
    assert_eq!(goto_in_local("loc_goto_g", "LIMIT;"), local_decl(6));
}

#[test]
fn file_with_only_local_consts_does_not_depend_on_the_exporting_file() {
    let (agent, root) = load_local("loc_deps");
    let file = agent
        .id_of(root.join("src/local.ts").to_str().unwrap())
        .unwrap();
    let d = agent.dependencies(file);
    let client = agent
        .id_of(root.join("src/client.ts").to_str().unwrap())
        .unwrap();
    let c = agent.dependencies(client);
    let _ = fs::remove_dir_all(root);
    assert!(
        !d.depends_on.iter().any(|p| p.ends_with("client.ts")),
        "{:?}",
        d.depends_on
    );
    assert!(
        !c.depended_by.iter().any(|p| p.ends_with("local.ts")),
        "{:?}",
        c.depended_by
    );
}

#[test]
fn goto_from_same_file_use_lands_on_non_exported_const() {
    let (agent, root) = load(&[("src/a.ts", SAME)], "ne_goto");
    let file = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let byte = SAME.find("BASE + p").unwrap();
    let got: Vec<_> = agent
        .goto_definition(file, byte)
        .into_iter()
        .map(|l| {
            (
                l.path.rsplit('/').next().unwrap().to_string(),
                l.line,
                l.column,
            )
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![("a.ts".to_string(), 1, 7)]);
}

#[test]
fn find_usages_on_non_exported_const_lists_same_file_use() {
    let (agent, root) = load(&[("src/a.ts", SAME)], "ne_usages");
    let file = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let byte = SAME.find("BASE").unwrap();
    let got: Vec<_> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| (l.line, l.column))
        .collect();
    let _ = fs::remove_dir_all(root);
    assert_eq!(got, vec![(2, 41)]);
}

#[test]
fn exported_const_usages_exclude_if_and_for_block_consts() {
    let (agent, root) = load_block("blk_usages");
    let file = agent
        .id_of(root.join("src/client.ts").to_str().unwrap())
        .unwrap();
    let byte = LOC_CLIENT.find("LIMIT").unwrap();
    let mut got: Vec<_> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| (l.path.rsplit('/').next().unwrap().to_string(), l.line))
        .collect();
    let _ = fs::remove_dir_all(root);
    got.sort();
    assert_eq!(
        got,
        vec![("use.ts".to_string(), 1), ("use.ts".to_string(), 2)]
    );
}

#[test]
fn destructured_exported_name_is_found_from_another_file() {
    let m = "const obj = { a: { go() {} }, b: 1 };\n\
export const { a, b: renamed } = obj;\n";
    let u = "import { a } from './m';\n\
a.go();\n";
    let (agent, root) = load(&[("src/m.ts", m), ("src/u.ts", u)], "ds_use");
    let file = agent
        .id_of(root.join("src/m.ts").to_str().unwrap())
        .unwrap();
    let byte = m.find("{ a,").unwrap() + 2;
    let mut got: Vec<_> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| {
            (
                l.path.rsplit('/').next().unwrap().to_string(),
                l.line,
                l.column,
                l.kind,
            )
        })
        .collect();
    let _ = fs::remove_dir_all(root);
    got.sort();
    let imp = ("u.ts".to_string(), 1, 10, Some("import"));
    let call = ("u.ts".to_string(), 2, 1, None);
    assert_eq!(got, vec![imp, call]);
}
