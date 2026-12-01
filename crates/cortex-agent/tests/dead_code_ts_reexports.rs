// dead code in ts: defs re-exported from an api file (export *, export * as,
// export type *, export { a } from), transitively, are public api.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn defs_re_exported_from_an_api_file_are_public_api() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{ \"name\": \"x\", \"exports\": { \".\": \"./src/index.ts\" } }\n",
        ),
        (
            "src/index.ts",
            "export * from \"./external.js\";\nexport * as helpers from \"./helpers.js\";\nexport type * from \"./types.js\";\nexport { named } from \"./named.js\";\n",
        ),
        ("src/external.ts", "export * from \"./errors.js\";\n"),
        (
            "src/errors.ts",
            "export type Flat<T> = { value: T };\n\nexport function fail() {\n  return 1;\n}\n\nexport const CODE = 2;\n",
        ),
        ("src/helpers.ts", "export function help() {\n  return 1;\n}\n"),
        (
            "src/types.ts",
            "export interface Shape {\n  w: number;\n}\n\nexport type Id = string;\n",
        ),
        (
            "src/named.ts",
            "export function named() {\n  return 1;\n}\n\nexport function other() {\n  return 2;\n}\n",
        ),
        (
            "src/internal.ts",
            "export function hidden() {\n  return 3;\n}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead(
                "src/internal.ts",
                1,
                "def",
                "hidden",
                "exact",
                "src/internal.ts:1"
            ),
            dead(
                "src/internal.ts",
                1,
                "file",
                "internal.ts",
                "exact",
                "src/internal.ts:1"
            ),
            dead("src/named.ts", 5, "def", "other", "exact", "src/named.ts:5"),
        ]
    );
}
