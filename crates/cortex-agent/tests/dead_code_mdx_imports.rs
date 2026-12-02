// dead code in ts: a .mdx file under the root that imports a component with a
// relative specifier keeps that file and its exported defs live.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn components_imported_by_mdx_content_are_live() {
    let p = DeadProj::new(&[
        (
            "package.json",
            "{ \"name\": \"x\", \"main\": \"src/index.ts\" }\n",
        ),
        ("src/index.ts", "export function main() {\n  return 1;\n}\n"),
        (
            "content/index.mdx",
            "import { Silver } from '../components/silver';\nimport Gold from \"../components/gold.tsx\";\n\n# Title\n\n<Silver />\n<Gold />\n",
        ),
        (
            "components/silver.tsx",
            "export const Silver = () => null;\nfunction unusedLocal() {}\n",
        ),
        (
            "components/gold.tsx",
            "export default function Gold() { return null; }",
        ),
        ("components/orphan.tsx", "export const Orphan = () => null;"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead(
                "components/orphan.tsx",
                1,
                "def",
                "Orphan",
                "exact",
                "components/orphan.tsx:1"
            ),
            dead(
                "components/orphan.tsx",
                1,
                "file",
                "orphan.tsx",
                "exact",
                "components/orphan.tsx:1"
            ),
            dead(
                "components/silver.tsx",
                2,
                "def",
                "unusedLocal",
                "exact",
                "components/silver.tsx:2"
            ),
        ]
    );
}
