// a ts/tsx import alias resolves through the nearest tsconfig.json above the
// importing file (walking up directory by directory), with baseUrl and paths
// relative to that config's own directory. The nearest config owns the file:
// an outer config is not borrowed when it has no matching rule (add `extends`
// to inherit one).
use cortex_core::Engine;

const AT_ROOT: &str = r#"{"compilerOptions":{"paths":{"@/*":["./*"]}}}"#;
const AT_SRC: &str = r#"{"compilerOptions":{"paths":{"@/*":["./src/*"]}}}"#;
const AT_LIB: &str = r#"{"compilerOptions":{"paths":{"@/*":["./lib/*"]}}}"#;
const NO_PATHS: &str = r#"{"compilerOptions":{}}"#;
const BASE_SRC: &str = r#"{"compilerOptions":{"baseUrl":"src","paths":{"@/*":["*"]}}}"#;

const USE_USER: &str = "export function useUser() { return 1; }\n";
const PAGE: &str = "import { useUser } from '@/hooks/user';\n\
export function Page() { return useUser(); }\n";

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

// the paths of the files the useUser reference in `importer` resolves to
fn resolved_paths(engine: &Engine, importer: &str) -> Vec<String> {
    let file = engine.id_of(importer).expect("importer loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == file && r.name == "useUser")
        .expect("useUser reference");
    engine
        .graph()
        .resolve(&r)
        .into_iter()
        .map(|s| {
            ALL.iter()
                .find(|p| engine.id_of(p) == Some(s.file))
                .map(|p| p.to_string())
                .unwrap_or_else(|| format!("<unknown file {:?}>", s.file))
        })
        .collect()
}

// every path any test below loads, to turn file ids back into paths
const ALL: &[&str] = &[
    "apps/admin/hooks/user.ts",
    "apps/web/hooks/user.ts",
    "apps/web/src/hooks/user.ts",
    "decoy/hooks/user.ts",
    "hooks/user.ts",
    "src/hooks/user.ts",
    "lib/hooks/user.ts",
    "packages/ui/hooks/user.ts",
    "packages/ui/lib/hooks/user.ts",
    "packages/ui/src/hooks/user.ts",
];

// two apps with the same alias, admin listed first
fn two_apps() -> Engine {
    load(&[
        ("apps/admin/tsconfig.json", AT_ROOT),
        ("apps/admin/hooks/user.ts", USE_USER),
        ("apps/admin/page.tsx", PAGE),
        ("apps/web/tsconfig.json", AT_ROOT),
        ("apps/web/hooks/user.ts", USE_USER),
        ("apps/web/page.tsx", PAGE),
    ])
}

#[test]
fn web_page_alias_resolves_through_the_web_tsconfig() {
    let engine = two_apps();
    let got = resolved_paths(&engine, "apps/web/page.tsx");
    assert_eq!(got, vec!["apps/web/hooks/user.ts"]);
}

#[test]
fn admin_page_alias_resolves_through_the_admin_tsconfig() {
    let engine = two_apps();
    let got = resolved_paths(&engine, "apps/admin/page.tsx");
    assert_eq!(got, vec!["apps/admin/hooks/user.ts"]);
}

fn shadowed() -> Engine {
    load(&[
        ("tsconfig.json", AT_SRC),
        ("src/hooks/user.ts", USE_USER),
        ("page.tsx", PAGE),
        ("packages/ui/tsconfig.json", AT_LIB),
        ("packages/ui/lib/hooks/user.ts", USE_USER),
        ("packages/ui/page.tsx", PAGE),
    ])
}

#[test]
fn nested_tsconfig_shadows_the_root_alias_for_files_below_it() {
    let engine = shadowed();
    let got = resolved_paths(&engine, "packages/ui/page.tsx");
    assert_eq!(got, vec!["packages/ui/lib/hooks/user.ts"]);
}

#[test]
fn root_file_still_uses_the_root_alias_when_a_nested_tsconfig_exists() {
    let engine = shadowed();
    let got = resolved_paths(&engine, "page.tsx");
    assert_eq!(got, vec!["src/hooks/user.ts"]);
}

#[test]
fn nearest_config_without_a_matching_rule_does_not_borrow_the_next_one_up() {
    let engine = load(&[
        ("packages/ui/tsconfig.json", NO_PATHS),
        ("packages/ui/hooks/user.ts", USE_USER),
        ("packages/ui/src/hooks/user.ts", USE_USER),
        ("tsconfig.json", AT_SRC),
        ("src/hooks/user.ts", USE_USER),
        ("decoy/hooks/user.ts", USE_USER),
        ("packages/ui/page.tsx", PAGE),
    ]);
    // the unresolved alias falls back to every same-name def, not the one
    // src/hooks/user.ts the root alias would narrow it to
    let mut got = resolved_paths(&engine, "packages/ui/page.tsx");
    got.sort();
    assert_eq!(
        got,
        vec![
            "decoy/hooks/user.ts",
            "packages/ui/hooks/user.ts",
            "packages/ui/src/hooks/user.ts",
            "src/hooks/user.ts",
        ]
    );
}

#[test]
fn base_url_is_relative_to_its_own_tsconfig_directory() {
    let engine = load(&[
        ("src/hooks/user.ts", USE_USER),
        ("apps/web/hooks/user.ts", USE_USER),
        ("apps/web/tsconfig.json", BASE_SRC),
        ("apps/web/src/hooks/user.ts", USE_USER),
        ("apps/web/page.tsx", PAGE),
    ]);
    let got = resolved_paths(&engine, "apps/web/page.tsx");
    assert_eq!(got, vec!["apps/web/src/hooks/user.ts"]);
}
