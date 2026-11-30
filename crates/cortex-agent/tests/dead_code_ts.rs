// dead code in ts: package.json entry exports stay live, modules nobody
// imports are dead files, unused non-exported functions are dead defs.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn package_entry_exports_are_live_and_unused_local_fn_and_module_are_dead() {
    let p = DeadProj::new(&[
        ("package.json", "{ \"name\": \"x\", \"main\": \"src/index.ts\" }\n"),
        (
            "src/index.ts",
            "import { live } from \"./live\";\n\nexport function api() {\n  return live();\n}\n",
        ),
        (
            "src/live.ts",
            "export function live() {\n  return helper();\n}\n\nfunction helper() {\n  return 1;\n}\n\nfunction unused() {\n  return 2;\n}\n",
        ),
        ("src/orphan.ts", "console.log(\"x\");\n"),
        (
            "src/index.test.ts",
            "import { api } from \"./index\";\n\ntest(\"api\", () => {\n  api();\n});\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead("src/live.ts", 9, "def", "unused", "exact", "src/live.ts:9"),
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

#[test]
fn config_files_are_not_dead_files() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{ \"name\": \"x\", \"main\": \"src/index.ts\" }\n",
        ),
        ("src/index.ts", "export const a = 1;\n"),
        ("vite.config.ts", "console.log(\"cfg\");\n"),
    ]);
    assert_eq!(p.rows(), vec![]);
}
