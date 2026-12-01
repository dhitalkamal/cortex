// entry points in ts/js: package.json targets, next.js route files, and
// test files. file-level entries sit on line 1.
#[path = "common/entry.rs"]
mod entry;

use entry::{row, EpProj};

#[test]
fn package_json_targets_are_exports_and_bins_are_scripts() {
    let p = EpProj::new(&[
        (
            "package.json",
            "{\n  \"name\": \"x\",\n  \"main\": \"./src/index.js\",\n  \"module\": \"src/index.mjs\",\n  \"bin\": { \"mytool\": \"bin/cli.js\" },\n  \"exports\": { \".\": \"./src/entry.js\" }\n}\n",
        ),
        ("src/index.js", "export const a = 1;\n"),
        ("src/index.mjs", "export const b = 2;\n"),
        ("src/entry.js", "export const c = 3;\n"),
        ("bin/cli.js", "console.log(1);\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("bin/cli.js", 1, "script", "mytool"),
            row("src/entry.js", 1, "export", "."),
            row("src/index.js", 1, "export", "main"),
            row("src/index.mjs", 1, "export", "module"),
        ]
    );
    assert!(p.reason_of("export", "main").contains("package.json"));
}

#[test]
fn package_json_build_output_target_maps_to_its_source_entry() {
    let p = EpProj::new(&[
        ("package.json", "{ \"main\": \"dist/index.js\" }\n"),
        ("src/index.ts", "export const a = 1;\n"),
    ]);
    assert_eq!(p.rows(), vec![row("src/index.ts", 1, "export", "main")]);
    assert!(p.reason_of("export", "main").contains("package.json"));
}

#[test]
fn next_route_files_are_routes() {
    let p = EpProj::new(&[
        (
            "pages/index.tsx",
            "export default function Home() { return <div/>; }\n",
        ),
        (
            "pages/api/users.ts",
            "export default function handler() {}\n",
        ),
        (
            "app/page.tsx",
            "export default function Page() { return <div/>; }\n",
        ),
        (
            "app/dashboard/layout.tsx",
            "export default function L() { return <div/>; }\n",
        ),
        ("app/api/x/route.ts", "export function GET() {}\n"),
        (
            "components/Button.tsx",
            "export function Button() { return <b/>; }\n",
        ),
        ("lib/util.ts", "export const u = 1;\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("app/api/x/route.ts", 1, "route", "route"),
            row("app/dashboard/layout.tsx", 1, "route", "layout"),
            row("app/page.tsx", 1, "route", "page"),
            row("pages/api/users.ts", 1, "route", "users"),
            row("pages/index.tsx", 1, "route", "index"),
        ]
    );
}

#[test]
fn test_and_spec_files_are_tests() {
    let p = EpProj::new(&[
        ("src/sum.test.ts", "export const t = 1;\n"),
        ("src/ui.spec.tsx", "export const s = 1;\n"),
        ("src/sum.ts", "export const sum = 1;\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("src/sum.test.ts", 1, "test", "sum.test"),
            row("src/ui.spec.tsx", 1, "test", "ui.spec"),
        ]
    );
}
