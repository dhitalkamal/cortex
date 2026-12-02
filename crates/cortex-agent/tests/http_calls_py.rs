//! http_calls on python: requests and httpx calls, f-string and concat urls, clients, constants.
#[path = "common/http.rs"]
mod http;

use http::*;

fn py(src: &str, tag: &str) -> Vec<Row> {
    rows(&[("src/a.py", src)], tag)
}

#[test]
fn requests_methods_are_taken_from_the_function_name() {
    let src = "import requests\n\
requests.get(\"/a\")\n\
requests.post(\"/a\")\n\
requests.put(\"/a\")\n\
requests.patch(\"/a\")\n\
requests.delete(\"/a\")\n\
requests.head(\"/a\")\n\
requests.options(\"/a\")\n";
    let want: Vec<Row> = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]
        .iter()
        .map(|m| r(m, "/a", "exact", "requests"))
        .collect();
    assert_eq!(py(src, "py_methods"), want);
}

#[test]
fn the_url_keyword_argument_is_read() {
    let src = "import requests\nrequests.get(url=\"/x\")\n";
    assert_eq!(py(src, "py_kw"), vec![r("GET", "/x", "exact", "requests")]);
}

#[test]
fn requests_request_takes_the_method_from_its_argument() {
    let src = "import requests\n\
requests.request(\"POST\", \"/x\")\n\
requests.request(method=\"put\", url=\"/y\")\n";
    let want = vec![
        r("POST", "/x", "exact", "requests"),
        r("PUT", "/y", "exact", "requests"),
    ];
    assert_eq!(py(src, "py_request"), want);
}

#[test]
fn an_unknown_method_is_skipped() {
    let src = "import requests\nrequests.request(m, \"/x\")\n";
    assert_eq!(py(src, "py_method_unknown"), vec![]);
}

#[test]
fn f_strings_and_concatenation_give_placeholders() {
    let src = "import requests\n\
requests.get(f\"/users/{uid}\")\n\
requests.get(\"/users/\" + uid)\n\
requests.get(f\"/plain\")\n";
    let want = vec![
        r("GET", "/users/{}", "possible", "requests"),
        r("GET", "/users/{}", "possible", "requests"),
        r("GET", "/plain", "exact", "requests"),
    ];
    assert_eq!(py(src, "py_fstr"), want);
}

#[test]
fn same_file_string_constants_resolve_in_f_strings_and_concat() {
    let src = "import requests\n\
BASE = \"/api\"\n\
requests.get(f\"{BASE}/x\")\n\
requests.get(BASE + \"/y\")\n";
    let want = vec![
        r("GET", "/api/x", "exact", "requests"),
        r("GET", "/api/y", "exact", "requests"),
    ];
    assert_eq!(py(src, "py_const"), want);
}

#[test]
fn imported_constants_resolve_across_files() {
    let files = [
        ("src/config.py", "BASE = \"/api\"\n"),
        (
            "src/use.py",
            "import requests\nfrom config import BASE\nrequests.get(BASE + \"/x\")\n",
        ),
    ];
    let got = rows(&files, "py_import");
    assert_eq!(got, vec![r("GET", "/api/x", "exact", "requests")]);
}

#[test]
fn httpx_module_functions_and_request_are_found() {
    let src = "import httpx\n\
httpx.get(\"/a\")\n\
httpx.post(\"/b\")\n\
httpx.request(\"GET\", \"/c\")\n";
    let want = vec![
        r("GET", "/a", "exact", "httpx"),
        r("POST", "/b", "exact", "httpx"),
        r("GET", "/c", "exact", "httpx"),
    ];
    assert_eq!(py(src, "py_httpx"), want);
}

#[test]
fn an_httpx_client_base_url_is_prefixed() {
    let src = "import httpx\n\
client = httpx.Client(base_url=\"/api\")\n\
client.get(\"/users\")\n\
client.post(\"/users\")\n";
    let want = vec![
        r("GET", "/api/users", "exact", "httpx"),
        r("POST", "/api/users", "exact", "httpx"),
    ];
    assert_eq!(py(src, "py_client"), want);
}

#[test]
fn an_async_client_in_a_with_block_is_found() {
    let src = "import httpx\n\
async def load():\n\
\x20   async with httpx.AsyncClient(base_url=\"/api\") as client:\n\
\x20       await client.get(\"/users\")\n";
    assert_eq!(
        py(src, "py_async"),
        vec![r("GET", "/api/users", "exact", "httpx")]
    );
}

#[test]
fn a_client_base_url_can_be_a_same_file_constant() {
    let src = "import httpx\n\
ROOT = \"/api\"\n\
client = httpx.Client(base_url=ROOT)\n\
client.get(\"/users\")\n";
    assert_eq!(
        py(src, "py_client_const"),
        vec![r("GET", "/api/users", "exact", "httpx")]
    );
}

#[test]
fn a_requests_session_has_no_base() {
    let src = "import requests\ns = requests.Session()\ns.get(\"/x\")\n";
    assert_eq!(
        py(src, "py_session"),
        vec![r("GET", "/x", "exact", "requests")]
    );
}

#[test]
fn methods_on_parameters_and_unknown_receivers_are_not_reported() {
    let src = "import httpx\n\
def f(client):\n\
\x20   client.get(\"/a\")\n\
unknown.get(\"/b\")\n\
self.requests.get(\"/c\")\n\
my.get(\"/d\")\n";
    assert_eq!(py(src, "py_unrelated"), vec![]);
}

#[test]
fn absolute_urls_keep_only_the_path() {
    let src = "import requests\nrequests.get(\"https://api.example.com/v1/x?q=1\")\n";
    assert_eq!(
        py(src, "py_abs"),
        vec![r("GET", "/v1/x", "exact", "requests")]
    );
}

#[test]
fn a_fully_unknown_url_is_skipped() {
    let src = "import requests\nrequests.get(url)\nrequests.get(make())\n";
    assert_eq!(py(src, "py_unknown"), vec![]);
}

#[test]
fn an_import_alias_is_followed() {
    let src = "import requests as rq\nrq.get(\"/x\")\n";
    assert_eq!(
        py(src, "py_alias"),
        vec![r("GET", "/x", "exact", "requests")]
    );
}

#[test]
fn results_are_ordered_by_path_line_column_and_stable_across_loads() {
    let files = [
        (
            "src/b.py",
            "import requests\nrequests.get(\"/b2\"); requests.get(\"/b1\")\n",
        ),
        ("src/a.py", "import requests\n\nrequests.get(\"/a\")\n"),
    ];
    let (first, root) = full(&files, "py_order");
    let (second, root2) = full(&files, "py_order2");
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(root2);
    let tpl: Vec<_> = first.iter().map(|c| c.path_template.as_str()).collect();
    assert_eq!(tpl, vec!["/a", "/b2", "/b1"]);
    let pos: Vec<_> = first.iter().map(|c| (c.line, c.column)).collect();
    assert_eq!(pos, vec![(3, 1), (2, 1), (2, 22)]);
    let pos2: Vec<_> = second.iter().map(|c| (c.line, c.column)).collect();
    assert_eq!(pos, pos2);
}

#[test]
fn a_file_with_a_syntax_error_does_not_hide_other_files() {
    let files = [
        (
            "src/bad.py",
            "import requests\nrequests.get(\"/bad\" ;;; (((\n",
        ),
        ("src/good.py", "import requests\nrequests.get(\"/good\")\n"),
    ];
    let got = rows(&files, "py_syntax");
    assert!(got.contains(&r("GET", "/good", "exact", "requests")));
}

#[test]
fn line_column_path_raw_and_client_are_reported_for_the_call_start() {
    let src = "import requests\n\
def load():\n\
\x20   return requests.get(\n\
\x20       f\"/users/{uid}\",\n\
\x20   )\n";
    let (got, root) = full(&[("src/a.py", src)], "py_pos");
    let path = root.join("src/a.py").to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(root);
    let want = cortex_agent::HttpCall {
        method: "GET".to_string(),
        path_template: "/users/{}".to_string(),
        host: None,
        raw: "f\"/users/{uid}\"".to_string(),
        path,
        line: 3,
        column: 12,
        confidence: "possible",
        client: "requests".to_string(),
    };
    assert_eq!(got, vec![want]);
}
