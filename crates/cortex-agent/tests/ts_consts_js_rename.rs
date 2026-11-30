// rename of an exported const across two .js files: declaration, import
// specifier and member use all change.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const CLIENT: &str = "export const atsClient = make();\nexport const LIMIT = 20;\n";
const USE: &str = "import { atsClient, LIMIT } from './client';\n\
export function load() {\n\
  return atsClient.get('/x', { size: LIMIT });\n\
}\n";

fn rename_js(tag: &str, at_decl: bool, name: &str, new: &str) -> (String, String) {
    let files = [("src/client.js", CLIENT), ("src/use.js", USE)];
    let (mut agent, root) = load(&files, tag);
    let id = |f: &str| agent.id_of(root.join(f).to_str().unwrap()).unwrap();
    let (cid, uid) = (id("src/client.js"), id("src/use.js"));
    let (file, byte) = if at_decl {
        (cid, CLIENT.find(name).unwrap())
    } else {
        (uid, USE.rfind(name).unwrap())
    };
    let report = agent.rename(file, byte, new);
    let out = (agent.source(cid), agent.source(uid));
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    out
}

fn check_receiver(tag: &str, at_decl: bool) {
    let (c, u) = rename_js(tag, at_decl, "atsClient", "http");
    assert_eq!(c, CLIENT.replace("atsClient", "http"));
    assert_eq!(u, USE.replace("atsClient", "http"));
}

fn check_value(tag: &str, at_decl: bool) {
    let (c, u) = rename_js(tag, at_decl, "LIMIT", "MAX");
    assert_eq!(c, CLIENT.replace("LIMIT", "MAX"));
    assert_eq!(u, USE.replace("LIMIT", "MAX"));
}

#[test]
fn js_rename_receiver_const_at_declaration_updates_import_and_member_use() {
    check_receiver("jsr_recv_decl", true);
}

#[test]
fn js_rename_receiver_const_at_use_updates_declaration_and_import() {
    check_receiver("jsr_recv_use", false);
}

#[test]
fn js_rename_capitalized_const_at_declaration_updates_import_and_use() {
    check_value("jsr_val_decl", true);
}

#[test]
fn js_rename_capitalized_const_at_use_updates_declaration_and_import() {
    check_value("jsr_val_use", false);
}
