//! A ts/js file uses only the config that owns it: the nearest tsconfig.json
//! or jsconfig.json in an ancestor directory (tsconfig wins in one directory),
//! with its effective paths (`extends` followed). A nested config without the
//! alias does not borrow an outer one, even when it has no paths at all.
use cortex_core::Engine;

const USE_USER: &str = "export function useUser() { return 1; }\n";
const PAGE: &str = "import { useUser } from '@/hooks/user';\n\
export function Page() { return useUser(); }\n";
const PAGE_TILDE: &str = "import { useUser } from '~/hooks/user';\n\
export function Page() { return useUser(); }\n";

const AT_SRC: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}"#;
const AT_LIB: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["lib/*"]}}}"#;
const NO_PATHS: &str = r#"{"compilerOptions":{}}"#;
const EMPTY: &str = "{}";
const EXTENDS_ROOT: &str = r#"{"extends":"../../tsconfig.json"}"#;
const EXTENDS_ROOT_TILDE: &str = r#"{"extends":"../../tsconfig.json","compilerOptions":{"baseUrl":".","paths":{"~/*":["lib/*"]}}}"#;

// load files as one program, then resolve the useUser reference in `importer`
// to the sorted paths of the loaded files it lands in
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

// An alias nobody resolves falls back to same-name defs everywhere, so "the
// alias is not used" shows as the decoy def (outside every alias target) being
// reached too, where a working alias would narrow to its one target file.
const DECOY: &str = "decoy/hooks/user.ts";

fn assert_alias_unused(got: &[String]) {
    assert!(
        got.iter().any(|p| p == DECOY),
        "alias still narrowed the result: {got:?}"
    );
}

#[test]
fn nested_config_without_paths_does_not_borrow_the_root_alias() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            (DECOY, USE_USER),
            ("packages/ui/tsconfig.json", NO_PATHS),
            ("packages/ui/page.tsx", PAGE),
        ],
        "packages/ui/page.tsx",
    );
    assert_alias_unused(&got);
}

#[test]
fn root_importer_still_uses_the_root_alias_beside_a_pathless_nested_config() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            ("packages/ui/tsconfig.json", NO_PATHS),
            ("page.tsx", PAGE),
        ],
        "page.tsx",
    );
    assert_eq!(got, ["src/hooks/user.ts"]);
}

#[test]
fn nested_config_extending_the_root_inherits_its_alias() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            ("packages/ui/tsconfig.json", EXTENDS_ROOT),
            ("packages/ui/page.tsx", PAGE),
        ],
        "packages/ui/page.tsx",
    );
    assert_eq!(got, ["src/hooks/user.ts"]);
}

fn replaced_paths(page: &'static str) -> Vec<String> {
    resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            (DECOY, USE_USER),
            ("packages/ui/tsconfig.json", EXTENDS_ROOT_TILDE),
            ("packages/ui/lib/hooks/user.ts", USE_USER),
            ("packages/ui/page.tsx", page),
        ],
        "packages/ui/page.tsx",
    )
}

#[test]
fn own_paths_replace_the_base_paths_so_the_base_alias_is_gone() {
    // the base's `@/*` is not merged in: only `src/hooks/user.ts` could match it
    let got = replaced_paths(PAGE);
    assert_alias_unused(&got);
}

#[test]
fn own_paths_alias_still_resolves_after_replacing_the_base_paths() {
    let got = replaced_paths(PAGE_TILDE);
    assert_eq!(got, ["packages/ui/lib/hooks/user.ts"]);
}

#[test]
fn tsconfig_beside_a_jsconfig_wins_entirely_for_js_importers() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("jsconfig.json", AT_LIB),
            ("src/hooks/user.ts", USE_USER),
            ("lib/hooks/user.ts", USE_USER),
            ("page.js", PAGE),
        ],
        "page.js",
    );
    assert_eq!(got, ["src/hooks/user.ts"]);
}

#[test]
fn nested_jsconfig_without_paths_blocks_an_outer_tsconfig_alias() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            (DECOY, USE_USER),
            ("packages/ui/jsconfig.json", NO_PATHS),
            ("packages/ui/page.js", PAGE),
        ],
        "packages/ui/page.js",
    );
    assert_alias_unused(&got);
}

#[test]
fn nested_empty_config_owns_its_directory_and_blocks_the_root_alias() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            (DECOY, USE_USER),
            ("packages/ui/tsconfig.json", EMPTY),
            ("packages/ui/deep/page.tsx", PAGE),
        ],
        "packages/ui/deep/page.tsx",
    );
    assert_alias_unused(&got);
}

#[test]
fn nested_config_with_its_own_alias_still_wins_over_the_root() {
    let got = resolved(
        &[
            ("tsconfig.json", AT_SRC),
            ("src/hooks/user.ts", USE_USER),
            ("packages/ui/tsconfig.json", AT_LIB),
            ("packages/ui/lib/hooks/user.ts", USE_USER),
            ("packages/ui/page.tsx", PAGE),
        ],
        "packages/ui/page.tsx",
    );
    assert_eq!(got, ["packages/ui/lib/hooks/user.ts"]);
}
