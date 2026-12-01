// dead code in ts: a def used through an aliased named import (or exported
// under another name) is used, not dead.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

const PKG: &str = "{\"name\":\"x\",\"main\":\"src/index.ts\"}";
const HONO: &str = "export const render = () => 1;\nexport const unusedExport = () => 2;\n";

#[test]
fn a_def_called_through_an_aliased_named_import_is_used() {
    let p = DeadProj::new(&[
        ("package.json", PKG),
        ("src/hono.ts", HONO),
        (
            "src/index.ts",
            "import { render as renderHono } from \"./hono\";\nrenderHono();\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "src/hono.ts",
            2,
            "def",
            "unusedExport",
            "exact",
            "src/hono.ts:2"
        )]
    );
}

#[test]
fn a_def_passed_by_its_import_alias_in_an_array_is_used() {
    let p = DeadProj::new(&[
        ("package.json", PKG),
        ("src/hono.ts", HONO),
        (
            "src/index.ts",
            "import { render as renderHono } from \"./hono\";\n[renderHono].forEach((f) => f());\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "src/hono.ts",
            2,
            "def",
            "unusedExport",
            "exact",
            "src/hono.ts:2"
        )]
    );
}

#[test]
fn a_type_used_through_an_aliased_type_import_is_used() {
    let p = DeadProj::new(&[
        ("package.json", PKG),
        (
            "src/types.ts",
            "export interface Shape {\n  w: number;\n}\n",
        ),
        (
            "src/index.ts",
            "import type { Shape as S } from \"./types\";\nexport function f(x: S) {\n  return x;\n}\n",
        ),
    ]);
    assert_eq!(p.rows(), vec![]);
}

// already works today: guards the export-alias form while the import-alias
// forms above get fixed
#[test]
fn a_def_exported_under_another_name_is_used_through_that_name() {
    let p = DeadProj::new(&[
        ("package.json", PKG),
        (
            "src/m.ts",
            "const impl = () => 1;\nexport { impl as api };\n",
        ),
        ("src/index.ts", "import { api } from \"./m\";\napi();\n"),
    ]);
    assert_eq!(p.rows(), vec![]);
}
