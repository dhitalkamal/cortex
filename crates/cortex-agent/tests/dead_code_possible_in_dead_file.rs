// dead code: possible defs inside a dead file are covered by the file
// finding and dropped; exact defs there and possible defs in live files stay.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn possible_defs_inside_a_dead_file_are_dropped_but_exact_ones_and_live_file_possibles_stay() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{ \"name\": \"x\", \"main\": \"src/index.ts\" }\n",
        ),
        (
            "src/index.ts",
            "import { live } from \"./live\";\n\nexport function api() {\n  return live();\n}\n",
        ),
        (
            "src/live.ts",
            "export function live() {\n  return 1;\n}\n\nfunction outer() {\n  return inner();\n}\n\nfunction inner() {\n  return 2;\n}\n",
        ),
        (
            "src/orphan.ts",
            "function outer() {\n  return inner();\n}\n\nfunction inner() {\n  return 2;\n}\n\nfunction unused() {\n  return 3;\n}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead("src/live.ts", 5, "def", "outer", "exact", "src/live.ts:5"),
            dead(
                "src/live.ts",
                9,
                "def",
                "inner",
                "possible",
                "src/live.ts:6"
            ),
            dead(
                "src/orphan.ts",
                1,
                "def",
                "outer",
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
            dead(
                "src/orphan.ts",
                9,
                "def",
                "unused",
                "exact",
                "src/orphan.ts:9"
            ),
        ]
    );
}
