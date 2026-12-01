// package.json targets that point at build output (dist/, lib/, build/) map
// back to the source file under src/, even when the build output is not on
// disk. json targets are never entries, wildcard exports match whole dirs.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/entry.rs"]
mod entry;

use dead::{dead, DeadProj};
use entry::EpProj;

const PKG: &str = "{\"name\":\"x\",\"main\":\"dist/cjs/index.js\",\"module\":\"dist/index.js\",\"types\":\"dist/types/index.d.ts\",\"exports\":{\".\":{\"types\":\"./dist/types/index.d.ts\",\"import\":\"./dist/index.js\"},\"./sub\":{\"import\":\"./dist/sub/index.js\",\"types\":\"./dist/types/sub/index.d.ts\"},\"./package.json\":\"./package.json\"}}\n";

// distinct (path, line, kind) of every entry: several fields can point at
// one source file, and their names are not part of this behavior
fn spots(p: &EpProj) -> Vec<(String, usize, &'static str)> {
    let mut v: Vec<_> = p.rows().into_iter().map(|r| (r.0, r.1, r.2)).collect();
    v.sort();
    v.dedup();
    v
}

fn export(path: &str) -> (String, usize, &'static str) {
    (path.to_string(), 1, "export")
}

#[test]
fn dist_targets_map_back_to_sources_and_json_targets_are_ignored() {
    let p = EpProj::new(&[
        ("package.json", PKG),
        ("src/index.ts", "export const a = 1;\n"),
        ("src/sub/index.ts", "export const b = 2;\n"),
        ("src/orphan.ts", "export const c = 3;\n"),
    ]);
    assert_eq!(
        spots(&p),
        vec![export("src/index.ts"), export("src/sub/index.ts")]
    );
}

#[test]
fn lib_and_build_prefixes_and_bin_map_to_tsx_and_js_sources() {
    let p = EpProj::new(&[
        (
            "package.json",
            "{\"name\":\"y\",\"main\":\"lib/main.cjs\",\"module\":\"./build/ui.mjs\",\"bin\":{\"y\":\"dist/cli.js\"},\"types\":\"lib/main.d.cts\"}\n",
        ),
        ("src/main.js", "export const a = 1;\n"),
        ("src/ui.tsx", "export const b = 2;\n"),
        ("src/cli.ts", "console.log(1);\n"),
        ("src/other.ts", "export const c = 3;\n"),
    ]);
    assert_eq!(
        spots(&p),
        vec![
            ("src/cli.ts".to_string(), 1, "script"),
            export("src/main.js"),
            export("src/ui.tsx"),
        ]
    );
}

#[test]
fn wildcard_exports_make_every_file_under_the_pattern_dir_an_entry() {
    let p = EpProj::new(&[
        (
            "package.json",
            "{\"name\":\"z\",\"exports\":{\"./utils/*\":\"./dist/utils/*.js\",\"./locales/*\":\"./src/locales/*\"}}\n",
        ),
        ("src/utils/a.ts", "export const a = 1;\n"),
        ("src/locales/en.ts", "export const en = 1;\n"),
        ("src/other/c.ts", "export const c = 1;\n"),
    ]);
    assert_eq!(
        spots(&p),
        vec![export("src/locales/en.ts"), export("src/utils/a.ts")]
    );
}

#[test]
fn dist_mapped_sources_are_live_and_only_the_orphan_is_dead() {
    let p = DeadProj::new(&[
        ("package.json", PKG),
        ("src/index.ts", "export function api() {\n  return 1;\n}\n"),
        (
            "src/sub/index.ts",
            "export function sub() {\n  return 2;\n}\n",
        ),
        ("src/orphan.ts", "console.log(\"x\");\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "src/orphan.ts",
            1,
            "file",
            "orphan.ts",
            "exact",
            "src/orphan.ts:1"
        )]
    );
}
