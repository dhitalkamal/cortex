// a ts/tsx import alias resolves through the effective config of the nearest
// tsconfig.json, including paths and baseUrl inherited through `extends`
// (relative files, arrays, workspace packages). Targets resolve against the
// baseUrl of the config that defined them, or that config's own directory.
use cortex_core::Engine;

const USE_USER: &str = "export function useUser() { return 1; }\n";
const PAGE: &str = "import { useUser } from '@/hooks/user';\n\
export function Page() { return useUser(); }\n";

const BASE_SRC: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}"#;
const EXTENDS_BASE: &str = r#"{"extends":"./tsconfig.base.json"}"#;
const OLD_AND_LIB: &str =
    r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["old/*"],"~/*":["lib/*"]}}}"#;
const CHILD_SRC: &str = r#"{"extends":"../tsconfig.base.json","compilerOptions":{"baseUrl":"..","paths":{"@/*":["src/*"]}}}"#;
const OWN_SRC: &str = r#"{"compilerOptions":{"paths":{"@/*":["./src/*"]}}}"#;
const ACME_PKG: &str = r#"{"name":"@acme/tsconfig"}"#;

// load files as one program, then resolve the useUser reference in `importer`
// to the paths of the loaded files it lands in
fn resolved(files: &[(&str, &str)], importer: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
    );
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

fn inherited_files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("tsconfig.base.json", BASE_SRC),
        ("web/tsconfig.json", EXTENDS_BASE),
        ("src/hooks/user.ts", USE_USER),
        ("web/hooks/user.ts", USE_USER),
        ("web/src/hooks/user.ts", USE_USER),
        ("web/page.tsx", PAGE),
    ]
}

#[test]
fn alias_inherited_through_extends_resolves() {
    let mut files = inherited_files();
    files[1] = (
        "web/tsconfig.json",
        r#"{"extends":"../tsconfig.base.json"}"#,
    );
    assert_eq!(resolved(&files, "web/page.tsx"), vec!["src/hooks/user.ts"]);
}

#[test]
fn child_paths_replace_the_base_paths() {
    let files = [
        ("tsconfig.base.json", OLD_AND_LIB),
        ("web/tsconfig.json", CHILD_SRC),
        ("old/hooks/user.ts", USE_USER),
        ("src/hooks/user.ts", USE_USER),
        ("web/page.tsx", PAGE),
    ];
    assert_eq!(resolved(&files, "web/page.tsx"), vec!["src/hooks/user.ts"]);
}

#[test]
fn base_url_from_the_base_resolves_against_the_base_directory() {
    let files = [
        (
            "configs/tsconfig.base.json",
            r#"{"compilerOptions":{"baseUrl":"src"}}"#,
        ),
        (
            "web/tsconfig.json",
            r#"{"extends":"../configs/tsconfig.base.json","compilerOptions":{"paths":{"@/*":["*"]}}}"#,
        ),
        ("configs/src/hooks/user.ts", USE_USER),
        ("web/src/hooks/user.ts", USE_USER),
        ("web/hooks/user.ts", USE_USER),
        ("web/page.tsx", PAGE),
    ];
    assert_eq!(
        resolved(&files, "web/page.tsx"),
        vec!["configs/src/hooks/user.ts"]
    );
}

#[test]
fn paths_without_base_url_resolve_against_the_defining_config_directory() {
    let files = [
        ("configs/tsconfig.base.json", OWN_SRC),
        (
            "web/tsconfig.json",
            r#"{"extends":"../configs/tsconfig.base.json"}"#,
        ),
        ("configs/src/hooks/user.ts", USE_USER),
        ("web/src/hooks/user.ts", USE_USER),
        ("src/hooks/user.ts", USE_USER),
        ("web/page.tsx", PAGE),
    ];
    assert_eq!(
        resolved(&files, "web/page.tsx"),
        vec!["configs/src/hooks/user.ts"]
    );
}

#[test]
fn in_an_extends_array_the_later_entry_wins() {
    let files = [
        (
            "a.base.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["first/*"]}}}"#,
        ),
        (
            "b.base.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["second/*"]}}}"#,
        ),
        (
            "web/tsconfig.json",
            r#"{"extends":["../a.base.json","../b.base.json"]}"#,
        ),
        ("first/hooks/user.ts", USE_USER),
        ("second/hooks/user.ts", USE_USER),
        ("web/page.tsx", PAGE),
    ];
    assert_eq!(
        resolved(&files, "web/page.tsx"),
        vec!["second/hooks/user.ts"]
    );
}

fn leaf_with_extends(extends: &str) -> String {
    format!(r#"{{"extends":"{extends}","compilerOptions":{{"paths":{{"@/*":["./src/*"]}}}}}}"#)
}

fn leaf_resolution(leaf: &str, extra: Option<(&str, &str)>) -> Vec<String> {
    let mut files = vec![
        ("web/tsconfig.json", leaf),
        ("web/src/hooks/user.ts", USE_USER),
        ("web/hooks/user.ts", USE_USER),
        ("web/page.tsx", PAGE),
    ];
    files.extend(extra);
    resolved(&files, "web/page.tsx")
}

#[test]
fn an_extends_cycle_keeps_the_leaf_paths_working() {
    let leaf = leaf_with_extends("./b.json");
    let got = leaf_resolution(
        &leaf,
        Some(("web/b.json", r#"{"extends":"./tsconfig.json"}"#)),
    );
    assert_eq!(got, vec!["web/src/hooks/user.ts"]);
}

#[test]
fn a_missing_base_file_keeps_the_leaf_paths_working() {
    let got = leaf_resolution(&leaf_with_extends("../nope.json"), None);
    assert_eq!(got, vec!["web/src/hooks/user.ts"]);
}

#[test]
fn an_unloaded_package_base_keeps_the_leaf_paths_working() {
    let got = leaf_resolution(&leaf_with_extends("@tsconfig/node18"), None);
    assert_eq!(got, vec!["web/src/hooks/user.ts"]);
}

#[test]
fn a_workspace_package_without_exports_can_be_extended_by_name() {
    let files = [
        ("packages/tsconfig/package.json", ACME_PKG),
        ("packages/tsconfig/tsconfig.json", OWN_SRC),
        ("apps/web/tsconfig.json", r#"{"extends":"@acme/tsconfig"}"#),
        ("packages/tsconfig/src/hooks/user.ts", USE_USER),
        ("apps/web/src/hooks/user.ts", USE_USER),
        ("apps/web/page.tsx", PAGE),
    ];
    assert_eq!(
        resolved(&files, "apps/web/page.tsx"),
        vec!["packages/tsconfig/src/hooks/user.ts"]
    );
}

#[test]
fn load_order_does_not_change_inherited_resolution() {
    let mut files = inherited_files();
    files[1] = (
        "web/tsconfig.json",
        r#"{"extends":"../tsconfig.base.json"}"#,
    );
    files.reverse();
    let got = resolved(&files, "web/page.tsx");
    assert_eq!(got, vec!["src/hooks/user.ts"]);
}

#[test]
fn package_json_loaded_after_the_tsconfigs_still_supplies_the_base() {
    let files = [
        ("apps/web/tsconfig.json", r#"{"extends":"@acme/tsconfig"}"#),
        ("packages/tsconfig/tsconfig.json", OWN_SRC),
        ("apps/web/src/hooks/user.ts", USE_USER),
        ("packages/tsconfig/src/hooks/user.ts", USE_USER),
        ("apps/web/page.tsx", PAGE),
        ("packages/tsconfig/package.json", ACME_PKG),
    ];
    assert_eq!(
        resolved(&files, "apps/web/page.tsx"),
        vec!["packages/tsconfig/src/hooks/user.ts"]
    );
}

#[test]
fn absolute_paths_resolve_inherited_aliases_too() {
    let files = [
        ("/proj/tsconfig.base.json", BASE_SRC),
        ("/proj/tsconfig.json", EXTENDS_BASE),
        ("/proj/src/hooks/user.ts", USE_USER),
        ("/proj/hooks/user.ts", USE_USER),
        ("/proj/web/x.ts", PAGE),
    ];
    assert_eq!(
        resolved(&files, "/proj/web/x.ts"),
        vec!["/proj/src/hooks/user.ts"]
    );
}
