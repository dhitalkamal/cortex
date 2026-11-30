// exported destructured consts (`export const { a, b: renamed } = obj`, array
// patterns with holes): usages from the bound name, and renames that keep the
// property key or the hole positions while updating importers.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const OBJ: &str = "declare const obj: any;\nexport const { a, b: renamed } = obj;\n";
const OBJ_USE: &str = "import { a, renamed } from './m';\na.go();\nrenamed.run();\n";
const ARR: &str = "declare const arr: any;\nexport const [x, , y] = arr;\n";
const ARR_USE: &str = "import { x, y } from './m';\nx.go();\ny.run();\n";

fn hit(p: (usize, usize), kind: Option<&'static str>) -> Hit {
    ("u.ts".to_string(), p.0, p.1, kind)
}

fn usages(m: &str, u: &str, name: &str, tag: &str) -> Vec<Hit> {
    let (agent, root) = load(&[("src/m.ts", m), ("src/u.ts", u)], tag);
    let got = usages_at(&agent, &root, "src/m.ts", m, (name, 0));
    let _ = fs::remove_dir_all(root);
    got
}

#[test]
fn renamed_object_binding_lists_importer_use_and_import() {
    let got = usages(OBJ, OBJ_USE, "renamed", "dl_obj_renamed");
    let want = vec![
        hit(pos(OBJ_USE, "renamed", 0), Some("import")),
        hit(pos(OBJ_USE, "renamed", 1), None),
    ];
    assert_eq!(got, want);
}

#[test]
fn array_binding_after_a_hole_lists_importer_use_and_import() {
    let got = usages(ARR, ARR_USE, "y]", "dl_arr_y");
    let want = vec![
        hit(pos(ARR_USE, "y", 0), Some("import")),
        hit(pos(ARR_USE, "y", 1), None),
    ];
    assert_eq!(got, want);
}

fn rename(m: &str, u: &str, name: &str, new: &str, tag: &str) -> (String, String) {
    let (mut agent, root) = load(&[("src/m.ts", m), ("src/u.ts", u)], tag);
    let id = |f: &str| agent.id_of(root.join(f).to_str().unwrap()).unwrap();
    let (mid, uid) = (id("src/m.ts"), id("src/u.ts"));
    // asked at the binding, past the declaration keyword, never at the property key
    let byte = m.find("export").unwrap() + m[m.find("export").unwrap()..].find(name).unwrap();
    let report = agent.rename(mid, byte, new);
    let out = (agent.source(mid), agent.source(uid));
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    out
}

#[test]
fn rename_renamed_binding_keeps_key_and_updates_importer() {
    let (m, u) = rename(OBJ, OBJ_USE, "renamed", "r2", "dl_rn_obj");
    assert_eq!(
        m,
        "declare const obj: any;\nexport const { a, b: r2 } = obj;\n"
    );
    assert_eq!(u, "import { a, r2 } from './m';\na.go();\nr2.run();\n");
}

#[test]
fn rename_array_binding_keeps_hole_and_updates_importer() {
    let (m, u) = rename(ARR, ARR_USE, "y", "y2", "dl_rn_arr");
    assert_eq!(
        m,
        "declare const arr: any;\nexport const [x, , y2] = arr;\n"
    );
    assert_eq!(u, "import { x, y2 } from './m';\nx.go();\ny2.run();\n");
}
