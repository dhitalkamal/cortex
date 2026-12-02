// ts/js rename scope: an import specifier is edited only when its module path
// resolves to the defining file and the symbol is a top-level export. Imports
// of a same-named export from another module, and class members, are left
// alone, and the edit report lists only files that really changed.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

// renames the first `needle` in `files[target]` (offset `skip` into the
// needle) to `new`; returns every file's text after the rename (same order as
// `files`) and the sorted base names in changed_files
fn rename_in(
    files: &[(&str, &str)],
    tag: &str,
    target: usize,
    needle: &str,
    skip: usize,
    new: &str,
) -> (Vec<String>, Vec<String>) {
    let (mut agent, root) = load(files, tag);
    let ids: Vec<_> = files
        .iter()
        .map(|(rel, _)| agent.id_of(root.join(rel).to_str().unwrap()).unwrap())
        .collect();
    let byte = files[target].1.find(needle).unwrap() + skip;
    let report = agent.rename(ids[target], byte, new);
    let texts = ids.iter().map(|id| agent.source(*id)).collect();
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    let mut changed: Vec<String> = report
        .changed_files
        .iter()
        .map(|p| p.rsplit('/').next().unwrap().to_string())
        .collect();
    changed.sort();
    (texts, changed)
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn const_rename_skips_import_from_unrelated_module() {
    let files = [
        ("a.ts", "export const LIMIT = 1;\n"),
        ("b.ts", "export const LIMIT = 2;\n"),
        (
            "c.ts",
            "import { LIMIT } from './b';\nexport const v = LIMIT;\n",
        ),
        (
            "d.ts",
            "import { LIMIT } from './a';\nexport const w = LIMIT;\n",
        ),
    ];
    let (t, changed) = rename_in(&files, "scope_const", 0, "LIMIT", 0, "MAX");
    assert_eq!(t[0], "export const MAX = 1;\n");
    assert_eq!(t[1], files[1].1);
    assert_eq!(t[2], files[2].1);
    assert_eq!(t[3], "import { MAX } from './a';\nexport const w = MAX;\n");
    assert_eq!(changed, strs(&["a.ts", "d.ts"]));
}

#[test]
fn function_rename_skips_import_from_unrelated_module() {
    let files = [
        ("a.ts", "export function go() {}\n"),
        ("b.ts", "export function go() {}\n"),
        ("c.ts", "import { go } from './b';\nexport const v = go;\n"),
        ("d.ts", "import { go } from './a';\nexport const w = go;\n"),
    ];
    let (t, changed) = rename_in(&files, "scope_fn", 0, "go", 0, "run");
    assert_eq!(t[0], "export function run() {}\n");
    assert_eq!(t[1], files[1].1);
    assert_eq!(t[2], files[2].1);
    assert_eq!(t[3], "import { run } from './a';\nexport const w = run;\n");
    assert_eq!(changed, strs(&["a.ts", "d.ts"]));
}

#[test]
fn const_rename_skips_aliased_import_from_unrelated_module() {
    let files = [
        ("a.ts", "export const LIMIT = 1;\n"),
        ("b.ts", "export const LIMIT = 2;\n"),
        (
            "c.ts",
            "import { LIMIT as L2 } from './b';\nexport const v = L2;\n",
        ),
        (
            "d.ts",
            "import { LIMIT as L1 } from './a';\nexport const w = L1;\n",
        ),
    ];
    let (t, changed) = rename_in(&files, "scope_alias", 0, "LIMIT", 0, "MAX");
    assert_eq!(t[0], "export const MAX = 1;\n");
    assert_eq!(t[1], files[1].1);
    assert_eq!(t[2], files[2].1);
    assert_eq!(
        t[3],
        "import { MAX as L1 } from './a';\nexport const w = L1;\n"
    );
    assert_eq!(changed, strs(&["a.ts", "d.ts"]));
}

#[test]
fn method_rename_leaves_same_named_export_import_alone() {
    let files = [
        (
            "m.ts",
            "export const get = 1;\nexport class A { get() { return 2; } }\n",
        ),
        (
            "u.ts",
            "import { get as g } from './m';\nexport const v = g;\n",
        ),
    ];
    let (t, changed) = rename_in(&files, "scope_method", 0, "get() {", 0, "fetch");
    assert_eq!(
        t[0],
        "export const get = 1;\nexport class A { fetch() { return 2; } }\n"
    );
    assert_eq!(t[1], files[1].1);
    assert_eq!(changed, strs(&["m.ts"]));
}

#[test]
fn const_rename_still_edits_import_with_extension() {
    let files = [
        ("a.ts", "export const LIMIT = 1;\n"),
        (
            "ext.ts",
            "import { LIMIT } from './a.ts';\nexport const v = LIMIT;\n",
        ),
    ];
    let (t, changed) = rename_in(&files, "scope_ext", 0, "LIMIT", 0, "MAX");
    assert_eq!(t[0], "export const MAX = 1;\n");
    assert_eq!(
        t[1],
        "import { MAX } from './a.ts';\nexport const v = MAX;\n"
    );
    assert_eq!(changed, strs(&["a.ts", "ext.ts"]));
}

#[test]
fn const_rename_still_edits_import_through_directory_index() {
    let files = [
        ("lib/index.ts", "export const LIMIT = 3;\n"),
        (
            "dir.ts",
            "import { LIMIT } from './lib';\nexport const w = LIMIT;\n",
        ),
    ];
    let (t, changed) = rename_in(&files, "scope_idx", 0, "LIMIT", 0, "MAX");
    assert_eq!(t[0], "export const MAX = 3;\n");
    assert_eq!(
        t[1],
        "import { MAX } from './lib';\nexport const w = MAX;\n"
    );
    assert_eq!(changed, strs(&["dir.ts", "index.ts"]));
}
