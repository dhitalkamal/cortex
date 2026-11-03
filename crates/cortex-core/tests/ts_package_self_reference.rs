// a bare specifier that names a workspace package (its package.json `name`)
// resolves through that package's `exports` map to a source file, so uses
// through `import * as z from "pkg/sub"` reach the definitions
use cortex_core::Engine;

const PKG: &str = r#"{
  "name": "zod",
  "exports": {
    ".": { "@zod/source": "./src/index.ts", "types": "./index.d.cts", "import": "./index.js" },
    "./mini": { "@zod/source": "./src/mini/index.ts", "import": "./mini/index.js" },
    "./locales/*": { "@zod/source": "./src/locales/*" }
  }
}"#;

fn load(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
    );
    engine
}

fn uses(engine: &Engine, file: &str, name: &str) -> usize {
    let id = engine.id_of(file).unwrap();
    let g = engine.graph();
    let def = g
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == name)
        .unwrap();
    cortex_core::index::Index::new(g)
        .resolve_all()
        .use_count(&def)
}

fn base() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/w/packages/zod/package.json", PKG),
        ("/w/packages/zod/src/index.ts", "export * from './mini/index.js';\n"),
        ("/w/packages/zod/src/mini/index.ts", "export * from './schemas.js';\n"),
        ("/w/packages/zod/src/mini/schemas.ts", "export function guid(): string { return ''; }\nexport function lonely(): string { return ''; }\n"),
        ("/w/packages/zod/src/locales/en.ts", "export function en(): number { return 1; }\n"),
    ]
}

#[test]
fn namespace_import_of_a_subpath_reaches_the_member() {
    let mut files = base();
    files.push((
        "/w/packages/zod/src/t.test.ts",
        "import * as z from 'zod/mini';\nexport const a = z.guid();\n",
    ));
    let e = load(&files);
    assert!(uses(&e, "/w/packages/zod/src/mini/schemas.ts", "guid") > 0);
    assert_eq!(uses(&e, "/w/packages/zod/src/mini/schemas.ts", "lonely"), 0);
}

#[test]
fn root_specifier_uses_the_dot_export() {
    let mut files = base();
    files.push((
        "/w/packages/zod/src/t.test.ts",
        "import * as z from 'zod';\nexport const a = z.guid();\n",
    ));
    let e = load(&files);
    assert!(uses(&e, "/w/packages/zod/src/mini/schemas.ts", "guid") > 0);
}

#[test]
fn named_import_of_a_subpath_reaches_the_definition() {
    let mut files = base();
    files.push((
        "/w/packages/zod/src/t.test.ts",
        "import { guid } from 'zod/mini';\nexport const a = guid();\n",
    ));
    let e = load(&files);
    assert!(uses(&e, "/w/packages/zod/src/mini/schemas.ts", "guid") >= 1);
}

#[test]
fn wildcard_subpath_maps_to_the_file() {
    let mut files = base();
    files.push((
        "/w/packages/zod/src/t.test.ts",
        "import { en } from 'zod/locales/en';\nexport const a = en();\n",
    ));
    let e = load(&files);
    assert!(uses(&e, "/w/packages/zod/src/locales/en.ts", "en") >= 1);
}

#[test]
fn other_package_names_stay_external() {
    let mut files = base();
    files.push((
        "/w/packages/zod/src/t.test.ts",
        "import * as z from 'zodiac/mini';\nexport const a = z.guid();\n",
    ));
    let e = load(&files);
    assert_eq!(uses(&e, "/w/packages/zod/src/mini/schemas.ts", "guid"), 0);
}
