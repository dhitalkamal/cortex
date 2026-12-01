// dead code in ts: a file named by a module re-export statement
// (export { a } from, export type { T } from) counts as imported when the
// re-exporting file is live; a re-export from a dead file does not.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn files_named_by_export_from_in_a_live_file_are_not_dead() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{\"name\":\"x\",\"exports\":{\".\":\"./src/index.ts\"}}\n",
        ),
        (
            "src/index.ts",
            "export { serveStatic } from \"./impl\";\nexport type { Opts } from \"./opts\";\n",
        ),
        (
            "src/impl.ts",
            "const mod = () => 1;\nexport { mod as serveStatic };\n",
        ),
        ("src/opts.ts", "export type Opts = { a: number };\n"),
        ("src/orphan.ts", "export const lonely = 1;\n"),
        (
            "src/dead_reexporter.ts",
            "export { x } from \"./only_by_dead\";\n",
        ),
        ("src/only_by_dead.ts", "export const x = 1;\n"),
    ]);
    // impl.ts and opts.ts are named by live re-exports: no dead file row. the
    // dead re-exporter does not make only_by_dead.ts live.
    assert_eq!(
        p.rows(),
        vec![
            dead(
                "src/dead_reexporter.ts",
                1,
                "file",
                "dead_reexporter.ts",
                "exact",
                "src/dead_reexporter.ts:1"
            ),
            dead(
                "src/only_by_dead.ts",
                1,
                "def",
                "x",
                "possible",
                "src/dead_reexporter.ts:1"
            ),
            dead(
                "src/orphan.ts",
                1,
                "def",
                "lonely",
                "exact",
                "src/orphan.ts:1"
            ),
            dead(
                "src/orphan.ts",
                1,
                "file",
                "orphan.ts",
                "exact",
                "src/orphan.ts:1"
            ),
        ]
    );
}
