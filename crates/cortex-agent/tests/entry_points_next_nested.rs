// next.js route files in a nested package (monorepo root as project root):
// the package dir is a route base too, not only the project root.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/entry.rs"]
mod entry;

use dead::{dead, DeadProj};
use entry::{row, EpProj};

const FILES: &[(&str, &str)] = &[
    (
        "package.json",
        "{ \"name\": \"root\", \"private\": true }\n",
    ),
    ("packages/docs/package.json", "{ \"name\": \"docs\" }\n"),
    (
        "packages/docs/app/page.tsx",
        "export default function Page() { return <div/>; }\n",
    ),
    (
        "packages/docs/app/api/search/route.ts",
        "export function GET() {}\n",
    ),
    (
        "packages/docs/pages/api/hello.ts",
        "export default function handler() {}\n",
    ),
    ("packages/docs/lib/helper.ts", "export const h = 1;\n"),
];

#[test]
fn nested_package_next_route_files_are_routes() {
    let p = EpProj::new(FILES);
    assert_eq!(
        p.rows(),
        vec![
            row("packages/docs/app/api/search/route.ts", 1, "route", "route"),
            row("packages/docs/app/page.tsx", 1, "route", "page"),
            row("packages/docs/pages/api/hello.ts", 1, "route", "hello"),
        ]
    );
}

#[test]
fn nested_package_route_files_are_not_dead_but_unused_helper_is() {
    let p = DeadProj::new(FILES);
    assert_eq!(
        p.rows(),
        vec![
            dead(
                "packages/docs/lib/helper.ts",
                1,
                "def",
                "h",
                "exact",
                "packages/docs/lib/helper.ts:1"
            ),
            dead(
                "packages/docs/lib/helper.ts",
                1,
                "file",
                "helper.ts",
                "exact",
                "packages/docs/lib/helper.ts:1"
            )
        ]
    );
}
