// a relative js/ts specifier reaches only the file the path names from the
// importer's directory, never a same-keyed file in another directory tree.
use cortex_core::Engine;

const UTILS_PKG: &str = r#"{"name":"@plane/utils","exports":{".":"./dist/index.js"}}"#;
const BARREL: &str = "export * from \"./file\";\n";
const DIR_BARREL: &str = "export * from \"./helper\";\n";
const UTILS_DEF: &str = "export const getAssetIdFromUrl = (u: string) => { return u; };\n";
const OTHER_DEF: &str = "export function getAssetIdFromUrl(u: string) { return 1; }\n";
const PLANE_IMPORTER: &str = "import { getAssetIdFromUrl } from \"@plane/utils\";\n\
export function create() { return getAssetIdFromUrl(\"x\"); }\n";

const F_DEF: &str = "export function f() { return 1; }\n";
const F_IMPORTER: &str = "import { f } from \"./util\";\n\
export function run() { return f(); }\n";

// load files as one program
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

// the sorted paths of the files the `name` call in `importer` resolves to
fn resolved_paths(
    engine: &Engine,
    files: &[(&str, &str)],
    importer: &str,
    name: &str,
) -> Vec<String> {
    let file = engine.id_of(importer).expect("importer loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == file && r.name == name)
        .expect("reference");
    let mut got: Vec<String> = engine
        .graph()
        .resolve(&r)
        .into_iter()
        .map(|s| {
            files
                .iter()
                .find(|(p, _)| engine.id_of(p) == Some(s.file))
                .map(|(p, _)| p.to_string())
                .unwrap_or_else(|| format!("<unknown file {:?}>", s.file))
        })
        .collect();
    got.sort();
    got
}

#[test]
fn barrel_relative_specifier_ignores_same_keyed_file_in_another_package() {
    let importer = "apps/web/components/project/create-project-modal.tsx";
    let files = [
        ("packages/utils/package.json", UTILS_PKG),
        ("packages/utils/src/index.ts", BARREL),
        ("packages/utils/src/file.ts", UTILS_DEF),
        ("packages/services/src/file/index.ts", DIR_BARREL),
        ("packages/services/src/file/helper.ts", OTHER_DEF),
        (importer, PLANE_IMPORTER),
    ];
    let engine = load(&files);
    assert_eq!(
        resolved_paths(&engine, &files, importer, "getAssetIdFromUrl"),
        vec!["packages/utils/src/file.ts"]
    );
}

#[test]
fn relative_specifier_ignores_same_keyed_directory_module_elsewhere() {
    let importer = "a/src/main.ts";
    let files = [
        ("a/src/util.ts", F_DEF),
        ("b/src/util/index.ts", F_DEF),
        (importer, F_IMPORTER),
    ];
    let engine = load(&files);
    assert_eq!(
        resolved_paths(&engine, &files, importer, "f"),
        vec!["a/src/util.ts"]
    );
}

#[test]
fn relative_specifier_still_reaches_directory_index() {
    let importer = "a/src/main.ts";
    let files = [("a/src/util/index.ts", F_DEF), (importer, F_IMPORTER)];
    let engine = load(&files);
    assert_eq!(
        resolved_paths(&engine, &files, importer, "f"),
        vec!["a/src/util/index.ts"]
    );
}
