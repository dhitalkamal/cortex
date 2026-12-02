//! http_calls on ts/js: fetch calls, methods, template and concat urls, constants.
#[path = "common/http.rs"]
mod http;

use http::*;

#[test]
fn fetch_with_a_literal_path_is_a_get() {
    let got = rows_of("fetch(\"/api/users\");\n", "f_get");
    assert_eq!(got, vec![r("GET", "/api/users", "exact", "fetch")]);
}

#[test]
fn fetch_with_a_literal_method_uses_it_upper_cased() {
    let src = "fetch(\"/a\", { method: \"POST\" });\n\
fetch(\"/b\", { method: \"delete\" });\n\
fetch(\"/c\", { headers: {} });\n";
    let got = rows_of(src, "f_method");
    let want = vec![
        r("POST", "/a", "exact", "fetch"),
        r("DELETE", "/b", "exact", "fetch"),
        r("GET", "/c", "exact", "fetch"),
    ];
    assert_eq!(got, want);
}

#[test]
fn fetch_with_a_non_literal_method_is_skipped() {
    let src = "declare const m: string;\nfetch(\"/a\", { method: m });\n";
    assert_eq!(rows_of(src, "f_method_unknown"), vec![]);
}

#[test]
fn template_literal_substitutions_become_placeholders() {
    let src = "declare const id: string; declare const pid: string;\n\
fetch(`/users/${id}`);\n\
fetch(`/users/${id}/posts/${pid}`);\n\
fetch(`/plain`);\n";
    let got = rows_of(src, "t_tmpl");
    let want = vec![
        r("GET", "/users/{}", "possible", "fetch"),
        r("GET", "/users/{}/posts/{}", "possible", "fetch"),
        r("GET", "/plain", "exact", "fetch"),
    ];
    assert_eq!(got, want);
}

#[test]
fn raw_keeps_the_url_expression_as_written() {
    let src = "declare const id: string;\nfetch(`/users/${id}`);\n";
    let (got, root) = full(&[("src/a.ts", src)], "t_raw");
    let _ = std::fs::remove_dir_all(root);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].raw, "`/users/${id}`");
}

#[test]
fn string_concatenation_is_joined_and_unknown_parts_are_placeholders() {
    let src = "declare const id: string;\n\
fetch(\"/users/\" + id);\n\
fetch(\"/api\" + \"/x\");\n";
    let got = rows_of(src, "t_concat");
    let want = vec![
        r("GET", "/users/{}", "possible", "fetch"),
        r("GET", "/api/x", "exact", "fetch"),
    ];
    assert_eq!(got, want);
}

#[test]
fn query_fragment_host_and_slashes_are_normalized() {
    let src = "fetch(\"/a?x=1#top\");\n\
fetch(\"https://h.example/api/x\");\n\
fetch(\"/a//b/\");\n\
fetch(\"/\");\n";
    let got = rows_of(src, "t_norm");
    let want = vec![
        r("GET", "/a", "exact", "fetch"),
        r("GET", "/api/x", "exact", "fetch"),
        r("GET", "/a/b", "exact", "fetch"),
        r("GET", "/", "exact", "fetch"),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_fully_unknown_url_is_skipped() {
    let src = "declare const url: string; declare function mk(): string;\n\
fetch(url);\nfetch(mk());\n";
    assert_eq!(rows_of(src, "t_unknown"), vec![]);
}

#[test]
fn same_file_constants_resolve_in_concat_and_template() {
    let src = "const BASE = \"/api\";\n\
fetch(BASE + \"/x\");\n\
fetch(`${BASE}/y`);\n";
    let got = rows_of(src, "c_same");
    let want = vec![
        r("GET", "/api/x", "exact", "fetch"),
        r("GET", "/api/y", "exact", "fetch"),
    ];
    assert_eq!(got, want);
}

#[test]
fn imported_constants_resolve_across_files() {
    let files = [
        ("src/config.ts", "export const BASE = \"/api\";\n"),
        (
            "src/use.ts",
            "import { BASE } from \"./config\";\nfetch(BASE + \"/x\");\n",
        ),
    ];
    let got = rows(&files, "c_import");
    assert_eq!(got, vec![r("GET", "/api/x", "exact", "fetch")]);
}

#[test]
fn reassigned_or_non_literal_constants_make_the_part_unknown() {
    let src = "let L = \"/api\"; L = \"/other\";\n\
declare function mk(): string;\n\
const N = mk();\n\
fetch(L + \"/x\");\n\
fetch(N + \"/y\");\n";
    let got = rows_of(src, "c_unknown");
    let want = vec![
        r("GET", "{}/x", "possible", "fetch"),
        r("GET", "{}/y", "possible", "fetch"),
    ];
    assert_eq!(got, want);
}
