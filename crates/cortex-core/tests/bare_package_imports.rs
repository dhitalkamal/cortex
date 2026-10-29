// bare npm package imports never fall back to a local definition in another
// file. relative imports and path aliases keep their existing behavior.
use cortex_core::{Engine, Symbol};

const HELPERS_TS: &str = "export function render() { return 1; }\n";

// the usages (as (file, start_byte) pairs) of the module-level `render`
// definition living in `def_file`.
fn render_usages(engine: &Engine, def_file: u32) -> Vec<(u32, usize)> {
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "render" && d.file == def_file)
        .expect("render definition");
    engine
        .graph()
        .usages(&def)
        .iter()
        .map(|u| (u.file, u.start_byte))
        .collect()
}

// resolve the call reference to `render` (the last one) in `file`.
fn resolve_call(engine: &Engine, file: u32) -> Vec<Symbol> {
    let r = engine
        .graph()
        .references()
        .into_iter()
        .filter(|r| r.file == file && r.name == "render")
        .next_back()
        .expect("render reference");
    engine.graph().resolve(&r)
}

// opens the defining file and a consumer importing `render` from `spec`.
fn setup(def_name: &str, use_name: &str, spec: &str) -> (Engine, u32, u32, String) {
    let mut engine = Engine::new();
    let def = engine.open(def_name, HELPERS_TS);
    let src = format!("import {{ render }} from '{spec}';\nrender();\n");
    let user = engine.open(use_name, &src);
    (engine, def, user, src)
}

fn assert_no_false_match(def_name: &str, use_name: &str, spec: &str) {
    let (engine, def, user, _) = setup(def_name, use_name, spec);
    assert_eq!(render_usages(&engine, def), Vec::<(u32, usize)>::new());
    let target = resolve_call(&engine, user);
    // binds to the import symbol itself, in the consumer file.
    assert_eq!(target.len(), 1, "{target:?}");
    assert_eq!(target[0].file, user);
}

#[test]
fn scoped_package_import_does_not_match_local_def_ts() {
    assert_no_false_match("helpers.ts", "app.ts", "@testing-library/react");
}

#[test]
fn unscoped_package_import_does_not_match_local_def_ts() {
    assert_no_false_match("helpers.ts", "app.ts", "some-pkg");
}

#[test]
fn scoped_package_import_does_not_match_local_def_tsx() {
    assert_no_false_match("helpers.tsx", "app.tsx", "@testing-library/react");
}

#[test]
fn scoped_package_import_does_not_match_local_def_js() {
    assert_no_false_match("helpers.js", "app.js", "@testing-library/react");
}

#[test]
fn unscoped_package_import_does_not_match_local_def_js() {
    assert_no_false_match("helpers.js", "app.js", "some-pkg");
}

#[test]
fn relative_imports_still_resolve_to_the_right_file() {
    for (spec, def_name, use_name) in [
        ("./helpers", "helpers.ts", "app.ts"),
        ("../helpers", "helpers.ts", "sub/app.ts"),
        ("./helpers", "helpers.js", "app.js"),
    ] {
        let mut engine = Engine::new();
        let other = engine.open("other.ts", "export function render() { return 2; }\n");
        let def = engine.open(def_name, HELPERS_TS);
        let src = format!("import {{ render }} from '{spec}';\nrender();\n");
        let user = engine.open(use_name, &src);
        let target = resolve_call(&engine, user);
        assert_eq!(target.len(), 1, "{spec}: {target:?}");
        assert_eq!(target[0].file, def, "{spec}");
        assert_eq!(render_usages(&engine, other), Vec::<(u32, usize)>::new());
    }
}

#[test]
fn path_alias_specifiers_still_resolve_permissively() {
    for spec in ["@/lib/x", "~/x", "#x"] {
        let (engine, def, user, src) = setup("helpers.ts", "app.ts", spec);
        let target = resolve_call(&engine, user);
        assert_eq!(target.len(), 1, "{spec}: {target:?}");
        assert_eq!(target[0].file, def, "{spec}");
        let call = src.rfind("render()").unwrap();
        assert!(
            render_usages(&engine, def).contains(&(user, call)),
            "{spec}: call should be a usage of the local def"
        );
    }
}
