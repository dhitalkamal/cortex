// dead code in ts: a live file doing `import * as ns from "./m"` can reach
// any export of m dynamically (ns[name]), so m's exported defs are live.
// non-exported defs and named-import-only modules keep exact reporting.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn namespace_imported_module_exports_are_not_dead() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{ \"name\": \"x\", \"main\": \"src/index.ts\" }\n",
        ),
        (
            "src/index.ts",
            "import * as tags from \"./tags\";\nimport { used } from \"./named\";\n\nexport function render(name: string) {\n  const t = (tags as any)[name];\n  used();\n  return t;\n}\n",
        ),
        (
            "src/tags.ts",
            "export function title() {}\n\nexport function script() {}\n\nfunction internalUnused() {}\n",
        ),
        (
            "src/named.ts",
            "export function used() {}\n\nexport function stale() {}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead("src/named.ts", 3, "def", "stale", "exact", "src/named.ts:3"),
            dead(
                "src/tags.ts",
                5,
                "def",
                "internalUnused",
                "exact",
                "src/tags.ts:5"
            ),
        ]
    );
}
