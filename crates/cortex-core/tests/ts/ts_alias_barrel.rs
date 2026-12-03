// a ts/tsx named import through an alias whose target is a directory barrel
// (index.ts re-exporting from siblings) resolves to the one definition under
// the importer's own app, not to same-named definitions in sibling apps.
use cortex_core::Engine;

const AT_ROOT: &str = r#"{"compilerOptions":{"paths":{"@/*":["./*"]}}}"#;
const AT_EXTENDS: &str = r#"{
  "extends": "@plane/typescript-config/react-router.json",
  "compilerOptions": {
    "baseUrl": ".",
    "paths": {"@/*": ["./*"], "package.json": ["./package.json"]}
  },
  "include": ["**/*.ts", "**/*.tsx"]
}"#;

const WEB_DEF: &str = "export const useUser = () => { return 1; };\n";
const FLAT_DEF: &str = "export const useUser = () => { return 2; };\n";
const STAR_BARREL: &str =
    "export * from \"./user-user\";\nexport * from \"./user-user-profile\";\n";
const NAMED_BARREL: &str = "export { useUser } from \"./user-user\";\n";
const PROFILE: &str = "export const useUserProfile = () => { return 3; };\n";
const PAGE: &str = "import { useUser, useUserPermissions } from \"@/hooks/store/user\";\n\
export function Page() { return useUser(); }\n";

const WEB_DEF_PATH: &str = "apps/web/hooks/store/user/user-user.ts";
const ALL: &[&str] = &[
    "apps/web/hooks/store/user/user-user.ts",
    "apps/web/hooks/store/user/index.ts",
    "apps/admin/hooks/store/use-user.tsx",
    "apps/space/hooks/store/use-user.ts",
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

// the sorted paths of the files the useUser reference in `importer` resolves to
fn resolved_paths(engine: &Engine, importer: &str) -> Vec<String> {
    let file = engine.id_of(importer).expect("importer loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == file && r.name == "useUser")
        .expect("useUser reference");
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

// three apps; web has the directory barrel, admin and space a flat file
fn plane(web_cfg: &str, barrel: &str, importer: &str) -> Engine {
    load(&[
        ("apps/admin/tsconfig.json", AT_ROOT),
        ("apps/admin/hooks/store/use-user.tsx", FLAT_DEF),
        ("apps/space/tsconfig.json", AT_ROOT),
        ("apps/space/hooks/store/use-user.ts", FLAT_DEF),
        ("apps/web/tsconfig.json", web_cfg),
        ("apps/web/hooks/store/user/index.ts", barrel),
        ("apps/web/hooks/store/user/user-user.ts", WEB_DEF),
        ("apps/web/hooks/store/user/user-user-profile.ts", PROFILE),
        (importer, PAGE),
    ])
}

#[test]
fn star_barrel_resolves_to_the_web_definition_only() {
    let engine = plane(AT_ROOT, STAR_BARREL, "apps/web/page.tsx");
    assert_eq!(
        resolved_paths(&engine, "apps/web/page.tsx"),
        vec![WEB_DEF_PATH]
    );
}

#[test]
fn star_barrel_with_extends_and_package_json_path_entry() {
    let engine = plane(AT_EXTENDS, STAR_BARREL, "apps/web/page.tsx");
    assert_eq!(
        resolved_paths(&engine, "apps/web/page.tsx"),
        vec![WEB_DEF_PATH]
    );
}

#[test]
fn star_barrel_from_a_deeper_importer() {
    let engine = plane(AT_EXTENDS, STAR_BARREL, "apps/web/components/a/b.tsx");
    assert_eq!(
        resolved_paths(&engine, "apps/web/components/a/b.tsx"),
        vec![WEB_DEF_PATH]
    );
}

#[test]
fn named_reexport_barrel_resolves_to_the_web_definition_only() {
    let engine = plane(AT_ROOT, NAMED_BARREL, "apps/web/page.tsx");
    assert_eq!(
        resolved_paths(&engine, "apps/web/page.tsx"),
        vec![WEB_DEF_PATH]
    );
}

// load_project hands the engine absolute paths, not paths relative to a root
#[test]
fn star_barrel_with_absolute_paths_as_load_project_gives_them() {
    let root = "/home/dev/plane";
    let files = [
        ("apps/admin/tsconfig.json", AT_ROOT),
        ("apps/admin/hooks/store/use-user.tsx", FLAT_DEF),
        ("apps/space/tsconfig.json", AT_ROOT),
        ("apps/space/hooks/store/use-user.ts", FLAT_DEF),
        ("apps/web/tsconfig.json", AT_EXTENDS),
        ("apps/web/hooks/store/user/index.ts", STAR_BARREL),
        ("apps/web/hooks/store/user/user-user.ts", WEB_DEF),
        ("apps/web/hooks/store/user/user-user-profile.ts", PROFILE),
        ("apps/web/page.tsx", PAGE),
    ];
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (format!("{root}/{p}"), s.to_string()))
            .collect(),
    );
    let file = engine
        .id_of(&format!("{root}/apps/web/page.tsx"))
        .expect("importer loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == file && r.name == "useUser")
        .expect("useUser reference");
    let mut got: Vec<String> = engine
        .graph()
        .resolve(&r)
        .into_iter()
        .map(|s| {
            ALL.iter()
                .find(|p| engine.id_of(&format!("{root}/{p}")) == Some(s.file))
                .map(|p| p.to_string())
                .unwrap_or_else(|| "<unknown>".to_string())
        })
        .collect();
    got.sort();
    assert_eq!(got, vec![WEB_DEF_PATH]);
}

#[test]
fn named_reexport_barrel_with_extends_from_a_deeper_importer() {
    let engine = plane(AT_EXTENDS, NAMED_BARREL, "apps/web/components/a/b.tsx");
    assert_eq!(
        resolved_paths(&engine, "apps/web/components/a/b.tsx"),
        vec![WEB_DEF_PATH]
    );
}
