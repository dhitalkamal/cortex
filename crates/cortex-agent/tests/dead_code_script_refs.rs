// dead code in ts and python: a source file that a package.json script or a
// github workflow / composite action names as a path argument of a command is
// an entry file, so it is not dead and its exported defs live.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn files_named_by_package_scripts_and_workflows_are_live() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{\"name\":\"x\",\"main\":\"src/index.ts\",\"scripts\":{\"check\":\"nub scripts/check.ts\",\"bench\":\"esbuild --bundle bench/run.ts | node\",\"gen\":\"python tools/gen.py --out dist/x.json\"}}\n",
        ),
        ("src/index.ts", "export function main() {}\n"),
        ("scripts/check.ts", "export function main() {}\n"),
        ("bench/run.ts", "console.log(1);\n"),
        ("tools/gen.py", "def build():\n    pass\n"),
        (
            ".github/workflows/ci.yml",
            "jobs:\n  t:\n    steps:\n      - run: bun ci/verify.ts > out.txt\n",
        ),
        ("ci/verify.ts", "export const v = 1;\n"),
        ("scripts/orphan.ts", "export const orphan = 1;\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead(
                "scripts/orphan.ts",
                1,
                "def",
                "orphan",
                "exact",
                "scripts/orphan.ts:1"
            ),
            dead(
                "scripts/orphan.ts",
                1,
                "file",
                "orphan.ts",
                "exact",
                "scripts/orphan.ts:1"
            ),
        ]
    );
}
