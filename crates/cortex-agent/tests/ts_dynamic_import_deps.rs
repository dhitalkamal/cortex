// dynamic `import("./x")` with a literal specifier adds a file dependency
// edge like a static import does, in ts, tsx, js and jsx importers; other
// string or call shapes add none.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::load;

// (depends_on, depended_by) of `rel`, paths relative to the project root
fn edges(files: &[(&str, &str)], tag: &str, rel: &str) -> (Vec<String>, Vec<String>) {
    let (agent, root) = load(files, tag);
    let id = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let d = agent.dependencies(id);
    let strip = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|p| {
                p.strip_prefix(root.to_str().unwrap())
                    .unwrap_or(&p)
                    .to_string()
            })
            .collect()
    };
    let out = (strip(d.depends_on), strip(d.depended_by));
    let _ = fs::remove_dir_all(root);
    out
}

const X: &str = "export const a = 1;\nexport const b = 2;\n";

fn assert_edge(importer: &str, text: &str, tag: &str) {
    let files = [("src/x.ts", X), (importer, text)];
    let (dep, _) = edges(&files, &format!("{tag}_i"), importer);
    assert_eq!(dep, vec!["/src/x.ts".to_string()], "importer side");
    let (_, by) = edges(&files, &format!("{tag}_x"), "src/x.ts");
    assert_eq!(by, vec![format!("/{importer}")], "exporter side");
}

#[test]
fn top_level_import_call_in_ts() {
    assert_edge("src/u.ts", "import(\"./x\");\n", "dd_top_ts");
}

#[test]
fn import_call_inside_function_in_ts() {
    let t = "export async function f() {\n  return import(\"./x\");\n}\n";
    assert_edge("src/u.ts", t, "dd_fn_ts");
}

#[test]
fn await_import_in_js() {
    let t = "export async function f() {\n  const m = await import('./x');\n  return m;\n}\n";
    assert_edge("src/u.js", t, "dd_await_js");
}

#[test]
fn await_import_in_jsx() {
    let t = "export async function f() {\n  await import(\"./x\");\n}\n";
    assert_edge("src/u.jsx", t, "dd_await_jsx");
}

#[test]
fn lazy_arrow_import_in_tsx() {
    let t = "declare function lazy(f: () => Promise<any>): any;\n\
export const P = lazy(() => import(\"./x\"));\n";
    assert_edge("src/u.tsx", t, "dd_lazy_tsx");
}

#[test]
fn lazy_default_export_page_gets_an_edge() {
    let page = "export default function Page() { return null; }\n";
    let t = "declare function lazy(f: () => Promise<any>): any;\n\
export const P = lazy(() => import(\"./Page\"));\n";
    let files = [("src/Page.tsx", page), ("src/App.tsx", t)];
    let (dep, _) = edges(&files, "dd_page_i", "src/App.tsx");
    assert_eq!(dep, vec!["/src/Page.tsx".to_string()]);
    let (_, by) = edges(&files, "dd_page_p", "src/Page.tsx");
    assert_eq!(by, vec!["/src/App.tsx".to_string()]);
}

#[test]
fn dependency_lists_are_sorted_and_stable() {
    let u = "export async function f() {\n  await import(\"./z\");\n  await import(\"./x\");\n  await import(\"./y\");\n}\n";
    let files = [
        ("src/x.ts", X),
        ("src/y.ts", X),
        ("src/z.ts", X),
        ("src/u.ts", u),
    ];
    let want: Vec<String> = ["/src/x.ts", "/src/y.ts", "/src/z.ts"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for n in 0..2 {
        let (dep, _) = edges(&files, &format!("dd_sorted_{n}"), "src/u.ts");
        assert_eq!(dep, want);
    }
}

fn assert_no_edge(text: &str, tag: &str) {
    let files = [("src/x.ts", X), ("src/u.ts", text)];
    let (dep, _) = edges(&files, &format!("{tag}_i"), "src/u.ts");
    assert!(dep.is_empty(), "{dep:?}");
    let (_, by) = edges(&files, &format!("{tag}_x"), "src/x.ts");
    assert!(by.is_empty(), "{by:?}");
}

#[test]
fn non_literal_specifier_adds_no_edge() {
    assert_no_edge(
        "export async function f(name: string) {\n  return import(name);\n}\n",
        "dd_neg_var",
    );
}

#[test]
fn template_with_substitution_adds_no_edge() {
    assert_no_edge(
        "export async function f(n: string) {\n  return import(`./${n}`);\n}\n",
        "dd_neg_tpl",
    );
}

#[test]
fn string_outside_an_import_call_adds_no_edge() {
    assert_no_edge(
        "export const p = \"./x\";\nexport const q = ['./x'];\n",
        "dd_neg_str",
    );
}

#[test]
fn method_named_import_adds_no_edge() {
    assert_no_edge(
        "declare const obj: any;\nobj.import(\"./x\");\n",
        "dd_neg_method",
    );
}
