//! jsconfig.json is a leaf config like tsconfig.json: .js and .jsx importers
//! resolve aliases through it (including `extends`), and when both files sit
//! in one directory tsconfig.json wins entirely.
use cortex_core::Engine;

const USE_USER: &str = "export function useUser() { return 1; }\n";
const PAGE: &str = "import { useUser } from '@/hooks/user';\n\
export function Page() { return useUser(); }\n";

const SRC_CFG: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}"#;
const LIB_CFG: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["lib/*"]}}}"#;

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

// resolve in the given order and in the reverse order
fn both_orders(files: &[(&str, &str)], importer: &str) -> [Vec<String>; 2] {
    let mut rev = files.to_vec();
    rev.reverse();
    [resolved(files, importer), resolved(&rev, importer)]
}

fn basic(importer: &'static str) -> Vec<(&'static str, &'static str)> {
    vec![
        ("jsconfig.json", SRC_CFG),
        ("src/hooks/user.ts", USE_USER),
        ("decoy/hooks/user.ts", USE_USER),
        ("lib/hooks/user.ts", USE_USER),
        (importer, PAGE),
    ]
}

#[test]
fn a_js_importer_resolves_an_alias_through_jsconfig() {
    let files = basic("app/page.js");
    assert_eq!(resolved(&files, "app/page.js"), vec!["src/hooks/user.ts"]);
}

#[test]
fn jsconfig_resolution_does_not_depend_on_load_order() {
    let files = basic("app/page.js");
    let want = vec!["src/hooks/user.ts"];
    assert_eq!(both_orders(&files, "app/page.js"), [want.clone(), want]);
}

#[test]
fn a_jsx_importer_resolves_an_alias_through_jsconfig() {
    let files = basic("app/page.jsx");
    assert_eq!(resolved(&files, "app/page.jsx"), vec!["src/hooks/user.ts"]);
}

#[test]
fn tsconfig_wins_entirely_over_jsconfig_in_one_directory() {
    for importer in ["app/page.js", "app/page.ts"] {
        let files = [
            ("tsconfig.json", SRC_CFG),
            ("jsconfig.json", LIB_CFG),
            ("src/hooks/user.ts", USE_USER),
            ("lib/hooks/user.ts", USE_USER),
            (importer, PAGE),
        ];
        let want = vec!["src/hooks/user.ts"];
        assert_eq!(
            both_orders(&files, importer),
            [want.clone(), want],
            "importer {importer}"
        );
    }
}

#[test]
fn jsconfig_extends_a_base_for_a_js_importer() {
    for base in ["tsconfig.base.json", "jsconfig.base.json"] {
        let child = format!(r#"{{"extends":"../{base}"}}"#);
        let files = [
            (base, SRC_CFG),
            ("web/jsconfig.json", child.as_str()),
            ("src/hooks/user.ts", USE_USER),
            ("web/src/hooks/user.ts", USE_USER),
            ("web/hooks/user.ts", USE_USER),
            ("web/page.js", PAGE),
        ];
        let want = vec!["src/hooks/user.ts"];
        assert_eq!(
            both_orders(&files, "web/page.js"),
            [want.clone(), want],
            "base {base}"
        );
    }
}

#[test]
fn a_nested_jsconfig_beats_a_root_tsconfig_below_it_only() {
    let nested = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["inner/*"]}}}"#;
    let files = [
        ("tsconfig.json", SRC_CFG),
        ("web/jsconfig.json", nested),
        ("src/hooks/user.ts", USE_USER),
        ("web/inner/hooks/user.ts", USE_USER),
        ("web/src/hooks/user.ts", USE_USER),
        ("web/page.js", PAGE),
        ("app/page.ts", PAGE),
    ];
    assert_eq!(
        resolved(&files, "web/page.js"),
        vec!["web/inner/hooks/user.ts"]
    );
    assert_eq!(resolved(&files, "app/page.ts"), vec!["src/hooks/user.ts"]);
}
