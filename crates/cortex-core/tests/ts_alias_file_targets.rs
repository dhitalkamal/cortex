//! A tsconfig `paths` target may name a file with its extension
//! (`libs/ui/src/index.ts`) as well as a bare module path. Both resolve the
//! aliased import to that file, and graph importers see the importing file.
use cortex_core::index::Index;
use cortex_core::{Engine, FileId};

const BUTTON: &str = "export function Button() { return 1; }\n";
const APP: &str = "import { Button } from '~ui';\nexport function App() { return Button(); }\n";

fn config(alias: &str, target: &str) -> String {
    format!(r#"{{"compilerOptions":{{"baseUrl":".","paths":{{"{alias}":["{target}"]}}}}}}"#)
}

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

/// Paths of the files the `Button` reference in `importer` resolves to.
fn resolved(engine: &Engine, importer: &str) -> Vec<String> {
    let file = engine.id_of(importer).expect("importer loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == file && r.name == "Button")
        .expect("Button reference");
    let mut out: Vec<String> = engine
        .graph()
        .resolve(&r)
        .into_iter()
        .map(|s| path_of(engine, s.file))
        .collect();
    out.sort();
    out
}

/// Paths of the files importing the `Button` definition in `defined_in`.
fn importers(engine: &Engine, defined_in: &str) -> Vec<String> {
    let graph = engine.graph();
    let index = Index::new(graph);
    let file = engine.id_of(defined_in).expect("definition file loaded");
    let def = graph
        .definitions()
        .into_iter()
        .find(|d| d.file == file && d.name == "Button")
        .expect("Button definition");
    let mut out: Vec<String> = graph
        .importers_in(&index, &def)
        .into_iter()
        .map(|s| path_of(engine, s.file))
        .collect();
    out.sort();
    out
}

fn path_of(engine: &Engine, id: FileId) -> String {
    ALL.iter()
        .find(|p| engine.id_of(p) == Some(id))
        .map(|p| p.to_string())
        .unwrap_or_else(|| format!("<unknown file {id:?}>"))
}

const ALL: &[&str] = &[
    "libs/ui/src/index.ts",
    "libs/ui/src/index.tsx",
    "libs/x/src/ui.ts",
    "apps/a/src/shared.ts",
    "apps/b/src/shared.ts",
    "app.ts",
    "decoy/other.ts",
];

#[test]
fn target_with_ts_extension_resolves_to_that_file() {
    let cfg = config("~ui", "libs/ui/src/index.ts");
    let engine = load(&[
        ("tsconfig.json", &cfg),
        ("libs/ui/src/index.ts", BUTTON),
        ("decoy/other.ts", BUTTON),
        ("app.ts", APP),
    ]);
    assert_eq!(resolved(&engine, "app.ts"), vec!["libs/ui/src/index.ts"]);
}

#[test]
fn target_with_ts_extension_lists_the_importer() {
    let cfg = config("~ui", "libs/ui/src/index.ts");
    let engine = load(&[
        ("tsconfig.json", &cfg),
        ("libs/ui/src/index.ts", BUTTON),
        ("decoy/other.ts", BUTTON),
        ("app.ts", APP),
    ]);
    assert_eq!(importers(&engine, "libs/ui/src/index.ts"), vec!["app.ts"]);
    assert_eq!(importers(&engine, "decoy/other.ts"), Vec::<String>::new());
}

#[test]
fn wildcard_target_with_tsx_extension_resolves_and_lists_the_importer() {
    let cfg = config("~lib/*", "libs/*/src/index.tsx");
    let app = "import { Button } from '~lib/ui';\nexport function App() { return Button(); }\n";
    let engine = load(&[
        ("tsconfig.json", &cfg),
        ("libs/ui/src/index.tsx", BUTTON),
        ("decoy/other.ts", BUTTON),
        ("app.ts", app),
    ]);
    assert_eq!(resolved(&engine, "app.ts"), vec!["libs/ui/src/index.tsx"]);
    assert_eq!(importers(&engine, "libs/ui/src/index.tsx"), vec!["app.ts"]);
}

#[test]
fn extensionless_wildcard_target_still_resolves() {
    let cfg = config("~x/*", "libs/x/src/*");
    let app = "import { Button } from '~x/ui';\nexport function App() { return Button(); }\n";
    let engine = load(&[
        ("tsconfig.json", &cfg),
        ("libs/x/src/ui.ts", BUTTON),
        ("decoy/other.ts", BUTTON),
        ("app.ts", app),
    ]);
    assert_eq!(resolved(&engine, "app.ts"), vec!["libs/x/src/ui.ts"]);
    assert_eq!(importers(&engine, "libs/x/src/ui.ts"), vec!["app.ts"]);
}

#[test]
fn file_target_picks_only_the_named_file_among_same_module_path_files() {
    let cfg = config("~s", "apps/b/src/shared.ts");
    let app = "import { Button } from '~s';\nexport function App() { return Button(); }\n";
    let engine = load(&[
        ("tsconfig.json", &cfg),
        ("apps/a/src/shared.ts", BUTTON),
        ("apps/b/src/shared.ts", BUTTON),
        ("decoy/other.ts", BUTTON),
        ("app.ts", app),
    ]);
    assert_eq!(resolved(&engine, "app.ts"), vec!["apps/b/src/shared.ts"]);
    assert_eq!(importers(&engine, "apps/b/src/shared.ts"), vec!["app.ts"]);
    assert_eq!(
        importers(&engine, "apps/a/src/shared.ts"),
        Vec::<String>::new()
    );
}
