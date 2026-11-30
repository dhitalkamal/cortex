// ts/js top-level definitions named in a local export clause are exported
// like ones declared with `export`: importers link, renames reach them, and
// they are public and never reported unused.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const A_VAL: &str = "const foo = 1;\nexport { foo };\n";
const B_VAL: &str = "import { foo } from './a';\nexport const v = foo;\n";
const A_FN: &str = "function go() { return 1; }\nexport { go };\n";
const B_FN: &str = "import { go } from './a';\nexport const v = go();\n";
// linking importers through `export { a as b }` is not supported (known gap)
const A_ALIAS: &str = "const foo = 1;\nexport { foo as bar };\n";
const B_ALIAS: &str = "import { bar } from './a';\nexport const v = bar;\n";
const A_DEFAULT: &str = "const foo = 1;\nexport default foo;\n";
const B_DEFAULT: &str = "import dflt from './a';\nexport const v = dflt;\n";

// goto from the importer's use (second occurrence of `name`) lands here
fn goto_from_use(a: &str, b: &str, name: &str, tag: &str) -> Vec<(String, usize, usize)> {
    let (agent, root) = load(&[("a.ts", a), ("b.ts", b)], tag);
    let got = goto_at(&agent, &root, "b.ts", b, (name, 1));
    let _ = fs::remove_dir_all(root);
    got
}

fn check_public_and_used(a: &str, b: &str, name: &str, tag: &str) {
    let (agent, root) = load(&[("a.ts", a), ("b.ts", b)], tag);
    let outline = agent.outline();
    let diags: Vec<String> = agent.diagnostics().into_iter().map(|d| d.message).collect();
    let _ = fs::remove_dir_all(root);
    let public = outline.iter().any(|d| d.name == name && d.public);
    assert!(public, "{name} is not public: {diags:?}");
    assert!(
        !diags.iter().any(|m| m.contains(&format!("`{name}`"))),
        "{diags:?}"
    );
}

fn usages_from_decl(a: &str, b: &str, name: &str, tag: &str) -> Vec<Hit> {
    let (agent, root) = load(&[("a.ts", a), ("b.ts", b)], tag);
    let got = usages_at(&agent, &root, "a.ts", a, (name, 0));
    let _ = fs::remove_dir_all(root);
    got
}

#[test]
fn clause_exported_const_is_reached_by_importer_goto() {
    let got = goto_from_use(A_VAL, B_VAL, "foo", "xc_val_goto");
    assert_eq!(got, vec![("a.ts".to_string(), 1, 7)]);
}

#[test]
fn clause_exported_const_lists_import_and_use() {
    let got = usages_from_decl(A_VAL, B_VAL, "foo", "xc_val_use");
    let clause = ("a.ts".to_string(), 2, 10, None);
    let imp = ("b.ts".to_string(), 1, 10, Some("import"));
    let value = ("b.ts".to_string(), 2, 18, None);
    assert_eq!(got, vec![clause, imp, value]);
}

#[test]
fn clause_exported_const_is_public_and_not_unused() {
    check_public_and_used(A_VAL, B_VAL, "foo", "xc_val_pub");
}

#[test]
fn clause_exported_function_is_reached_by_importer_goto() {
    let got = goto_from_use(A_FN, B_FN, "go", "xc_fn_goto");
    assert_eq!(got, vec![("a.ts".to_string(), 1, 10)]);
}

#[test]
fn clause_exported_function_lists_import_and_call() {
    let got = usages_from_decl(A_FN, B_FN, "go", "xc_fn_use");
    let clause = ("a.ts".to_string(), 2, 10, None);
    let imp = ("b.ts".to_string(), 1, 10, Some("import"));
    let call = ("b.ts".to_string(), 2, 18, None);
    assert_eq!(got, vec![clause, imp, call]);
}

#[test]
fn clause_exported_function_is_public_and_not_unused() {
    check_public_and_used(A_FN, B_FN, "go", "xc_fn_pub");
}

#[test]
fn aliased_clause_export_is_public_and_not_unused() {
    check_public_and_used(A_ALIAS, B_ALIAS, "foo", "xc_alias_pub");
}

#[test]
fn rename_clause_exported_const_updates_clause_and_importer() {
    let (mut agent, root) = load(&[("a.ts", A_VAL), ("b.ts", B_VAL)], "xc_rename");
    let a = agent.id_of(root.join("a.ts").to_str().unwrap()).unwrap();
    let b = agent.id_of(root.join("b.ts").to_str().unwrap()).unwrap();
    let report = agent.rename(a, A_VAL.find("foo").unwrap(), "baz");
    let (a_out, b_out) = (agent.source(a), agent.source(b));
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    assert_eq!(a_out, "const baz = 1;\nexport { baz };\n");
    assert_eq!(b_out, "import { baz } from './a';\nexport const v = baz;\n");
}

#[test]
fn export_default_of_local_const_is_public_and_not_unused() {
    check_public_and_used(A_DEFAULT, B_DEFAULT, "foo", "xc_def_pub");
}

#[test]
fn export_default_of_local_const_goto_from_importer_reports() {
    let got = goto_from_use(A_DEFAULT, B_DEFAULT, "dflt", "xc_def_goto");
    assert_eq!(got, vec![("a.ts".to_string(), 1, 7)]);
}
