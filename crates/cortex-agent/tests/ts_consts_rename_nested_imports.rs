// ts/js rename: aliased import specifiers nested in module and namespace
// bodies still get the imported-name token rewritten, alias untouched.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const A_CONST: &str = "export const LIMIT = 20;\n";
const A_FN: &str = "export function fetchAll() { return 1; }\n";

// renames `old` in src/a.<a_ext>, loads `importer_name` with `importer`,
// returns the importer text after the rename
fn rename_with(
    tag: &str,
    a_src: &str,
    old: &str,
    importer_name: &str,
    importer: &str,
    new: &str,
) -> String {
    let files = [("src/a.ts", a_src), (importer_name, importer)];
    let (mut agent, root) = load(&files, tag);
    let a = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let imp = agent
        .id_of(root.join(importer_name).to_str().unwrap())
        .unwrap();
    let report = agent.rename(a, a_src.find(old).unwrap(), new);
    let out = agent.source(imp);
    let a_out = agent.source(a);
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    assert!(a_out.contains(new), "{a_out}");
    out
}

#[test]
fn rename_rewrites_aliased_import_in_export_declare_module() {
    let src = "export declare module \"m\" {\n\
  import { LIMIT as L } from \"./a\";\n\
  export const n: typeof L;\n\
}\n";
    let want = "export declare module \"m\" {\n\
  import { MAX as L } from \"./a\";\n\
  export const n: typeof L;\n\
}\n";
    let got = rename_with("nest_edm", A_CONST, "LIMIT", "src/b.ts", src, "MAX");
    assert_eq!(got, want);
}

#[test]
fn rename_rewrites_aliased_import_in_export_namespace() {
    let src = "export namespace N {\n\
  import { LIMIT as L } from \"./a\";\n\
  export const n = L + 1;\n\
}\n";
    let want = "export namespace N {\n\
  import { MAX as L } from \"./a\";\n\
  export const n = L + 1;\n\
}\n";
    let got = rename_with("nest_en", A_CONST, "LIMIT", "src/b.ts", src, "MAX");
    assert_eq!(got, want);
}

#[test]
fn rename_rewrites_aliased_import_in_export_declare_namespace() {
    let src = "export declare namespace N {\n\
  import { fetchAll as get } from \"./a\";\n\
  const r: typeof get;\n\
}\n";
    let want = "export declare namespace N {\n\
  import { loadAll as get } from \"./a\";\n\
  const r: typeof get;\n\
}\n";
    let got = rename_with("nest_edn", A_FN, "fetchAll", "src/b.ts", src, "loadAll");
    assert_eq!(got, want);
}

#[test]
fn rename_rewrites_aliased_import_in_dotted_namespace() {
    let src = "namespace A.B {\n\
  import { LIMIT as L } from \"./a\";\n\
  export const n = L + 1;\n\
}\n";
    let want = "namespace A.B {\n\
  import { MAX as L } from \"./a\";\n\
  export const n = L + 1;\n\
}\n";
    let got = rename_with("nest_dot", A_CONST, "LIMIT", "src/b.ts", src, "MAX");
    assert_eq!(got, want);
}

#[test]
fn rename_rewrites_aliased_import_in_nested_namespace() {
    let src = "namespace N {\n\
  namespace M {\n\
    import { fetchAll as get } from \"./a\";\n\
    export const r = get();\n\
  }\n\
}\n";
    let want = "namespace N {\n\
  namespace M {\n\
    import { loadAll as get } from \"./a\";\n\
    export const r = get();\n\
  }\n\
}\n";
    let got = rename_with("nest_nest", A_FN, "fetchAll", "src/b.ts", src, "loadAll");
    assert_eq!(got, want);
}

#[test]
fn rename_rewrites_aliased_import_in_tsx_namespace() {
    let src = "namespace N {\n\
  import { LIMIT as L } from \"./a\";\n\
  export const n = L + 1;\n\
}\n";
    let want = "namespace N {\n\
  import { MAX as L } from \"./a\";\n\
  export const n = L + 1;\n\
}\n";
    let got = rename_with("nest_tsx", A_CONST, "LIMIT", "src/b.tsx", src, "MAX");
    assert_eq!(got, want);
}

#[test]
fn rename_rewrites_aliased_import_in_function_body() {
    let src = "export function f() {\n\
  import { LIMIT as L } from \"./a\";\n\
  return L;\n\
}\n";
    let want = "export function f() {\n\
  import { MAX as L } from \"./a\";\n\
  return L;\n\
}\n";
    let got = rename_with("nest_fn", A_CONST, "LIMIT", "src/b.ts", src, "MAX");
    assert_eq!(got, want);
}
