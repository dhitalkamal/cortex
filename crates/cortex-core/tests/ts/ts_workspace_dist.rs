// a bare import of a workspace package whose package.json points only at built
// output under dist resolves to the package's src file, not to every
// same-named definition in the program.
use cortex_core::Engine;

const UTILS_PKG: &str = r#"{"name":"@scope/utils","exports":{".":"./dist/index.js","./package.json":"./package.json"}}"#;
const SUB_PKG: &str = r#"{"name":"@scope/utils","exports":{"./sub":"./dist/sub.js"}}"#;
const SRC_PKG: &str = r#"{"name":"@scope/utils","exports":{".":"./src/index.ts"}}"#;

const BARREL: &str = "export * from \"./file\";\n";
const UTILS_DEF: &str = "export const getAssetIdFromUrl = (u: string) => { return u; };\n";
const OTHER_DEF: &str = "export function getAssetIdFromUrl(u: string) { return 1; }\n";
const IMPORTER: &str = "import { getAssetIdFromUrl } from \"@scope/utils\";\n\
export function create() { return getAssetIdFromUrl(\"x\"); }\n";
const SUB_IMPORTER: &str = "import { getAssetIdFromUrl } from \"@scope/utils/sub\";\n\
export function create() { return getAssetIdFromUrl(\"x\"); }\n";

const IMPORTER_PATH: &str = "apps/web/components/create.tsx";
const ALL: &[&str] = &[
    "packages/utils/src/index.ts",
    "packages/utils/src/file.ts",
    "packages/utils/src/sub.ts",
    "apps/space/helpers/file.helper.ts",
    "packages/services/src/file/helper.ts",
];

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

// the sorted paths of the files the getAssetIdFromUrl call in the importer resolves to
fn resolved_paths(engine: &Engine) -> Vec<String> {
    let file = engine.id_of(IMPORTER_PATH).expect("importer loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == file && r.name == "getAssetIdFromUrl")
        .expect("getAssetIdFromUrl reference");
    let mut got: Vec<String> = engine
        .graph()
        .resolve(&r)
        .into_iter()
        .map(|s| {
            ALL.iter()
                .find(|p| engine.id_of(p) == Some(s.file))
                .map(|p| p.to_string())
                .unwrap_or_else(|| format!("<unknown file {:?}>", s.file))
        })
        .collect();
    got.sort();
    got
}

#[test]
fn dist_only_package_resolves_to_its_src_barrel_definition() {
    let engine = load(&[
        ("packages/utils/package.json", UTILS_PKG),
        ("packages/utils/src/index.ts", BARREL),
        ("packages/utils/src/file.ts", UTILS_DEF),
        ("apps/space/helpers/file.helper.ts", OTHER_DEF),
        ("packages/services/src/file/helper.ts", OTHER_DEF),
        (IMPORTER_PATH, IMPORTER),
    ]);
    assert_eq!(resolved_paths(&engine), vec!["packages/utils/src/file.ts"]);
}

#[test]
fn dist_subpath_export_resolves_to_its_src_file() {
    let engine = load(&[
        ("packages/utils/package.json", SUB_PKG),
        ("packages/utils/src/sub.ts", UTILS_DEF),
        ("apps/space/helpers/file.helper.ts", OTHER_DEF),
        ("packages/services/src/file/helper.ts", OTHER_DEF),
        (IMPORTER_PATH, SUB_IMPORTER),
    ]);
    assert_eq!(resolved_paths(&engine), vec!["packages/utils/src/sub.ts"]);
}

#[test]
fn exports_naming_a_ts_source_keep_resolving_to_it() {
    let engine = load(&[
        ("packages/utils/package.json", SRC_PKG),
        ("packages/utils/src/index.ts", BARREL),
        ("packages/utils/src/file.ts", UTILS_DEF),
        ("apps/space/helpers/file.helper.ts", OTHER_DEF),
        ("packages/services/src/file/helper.ts", OTHER_DEF),
        (IMPORTER_PATH, IMPORTER),
    ]);
    assert_eq!(resolved_paths(&engine), vec!["packages/utils/src/file.ts"]);
}
