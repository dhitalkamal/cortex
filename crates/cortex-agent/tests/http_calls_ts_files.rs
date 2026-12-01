//! http_calls on ts/js: file kinds, method and shadowed fetch, order, positions.
#[path = "common/http.rs"]
mod http;

use http::*;

#[test]
fn calls_in_js_jsx_and_tsx_files_are_found() {
    let files = [
        ("src/a.js", "fetch(\"/a\");\n"),
        (
            "src/b.jsx",
            "export const B = () => { fetch(\"/b\"); return null; };\n",
        ),
        (
            "src/c.tsx",
            "export const C = () => { fetch(\"/c\"); return null; };\n",
        ),
    ];
    let got = rows(&files, "k_ext");
    let want = vec![
        r("GET", "/a", "exact", "fetch"),
        r("GET", "/b", "exact", "fetch"),
        r("GET", "/c", "exact", "fetch"),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_method_named_fetch_is_not_a_fetch_call() {
    let src = "class K { go() { this.fetch(\"/x\"); } fetch(u: string) {} }\n\
const obj = { fetch(u: string) {} };\nobj.fetch(\"/y\");\n";
    assert_eq!(rows_of(src, "m_fetch"), vec![]);
}

#[test]
fn a_file_local_function_named_fetch_is_not_reported() {
    let src = "function fetch(u: string) { return u; }\nfetch(\"/x\");\n";
    assert_eq!(rows_of(src, "m_shadow"), vec![]);
}

#[test]
fn results_are_ordered_by_path_line_column_and_stable_across_loads() {
    let files = [
        ("src/b.ts", "fetch(\"/b2\"); fetch(\"/b1\");\n"),
        ("src/a.ts", "\nfetch(\"/a\");\n"),
    ];
    let (first, root) = full(&files, "d_order");
    let (second, root2) = full(&files, "d_order2");
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(root2);
    let tpl: Vec<_> = first.iter().map(|c| c.path_template.as_str()).collect();
    assert_eq!(tpl, vec!["/a", "/b2", "/b1"]);
    let cols: Vec<_> = first.iter().map(|c| (c.line, c.column)).collect();
    assert_eq!(cols, vec![(2, 1), (1, 1), (1, 15)]);
    let strip = |v: &[cortex_agent::HttpCall]| -> Vec<(String, usize, usize)> {
        v.iter()
            .map(|c| {
                (
                    c.path.rsplit('/').next().unwrap().to_string(),
                    c.line,
                    c.column,
                )
            })
            .collect()
    };
    assert_eq!(strip(&first), strip(&second));
}

#[test]
fn a_file_with_a_syntax_error_does_not_hide_other_files() {
    let files = [
        ("src/bad.ts", "fetch(\"/bad\" ;;; {{{\n"),
        ("src/good.ts", "fetch(\"/good\");\n"),
    ];
    let got = rows(&files, "d_syntax");
    assert!(got.contains(&r("GET", "/good", "exact", "fetch")));
}

#[test]
fn line_column_path_raw_and_client_are_reported_for_the_call_start() {
    let src = "import axios from \"axios\";\n\
const api = axios.create({ baseURL: \"/api\" });\n\
export async function load() {\n\
\x20\x20const r = await api.get(\n\
    \"/users\",\n\
  );\n\
  return r;\n\
}\n";
    let (got, root) = full(&[("src/a.ts", src)], "p_pos");
    let path = root.join("src/a.ts").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(root);
    let want = cortex_agent::HttpCall {
        method: "GET".to_string(),
        path_template: "/api/users".to_string(),
        host: None,
        raw: "\"/users\"".to_string(),
        path,
        line: 4,
        column: 19,
        confidence: "exact",
        client: "axios".to_string(),
    };
    assert_eq!(got, vec![want]);
}
