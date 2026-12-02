//! http_calls on ts/js: axios and ky calls, instances and base url joining.
#[path = "common/http.rs"]
mod http;

use http::*;

#[test]
fn axios_method_functions_use_their_name() {
    let src = "import axios from \"axios\";\n\
axios.get(\"/a\");\naxios.post(\"/b\");\naxios.put(\"/c\");\n\
axios.patch(\"/d\");\naxios.delete(\"/e\");\n";
    let got = rows_of(src, "a_methods");
    let want = vec![
        r("GET", "/a", "exact", "axios"),
        r("POST", "/b", "exact", "axios"),
        r("PUT", "/c", "exact", "axios"),
        r("PATCH", "/d", "exact", "axios"),
        r("DELETE", "/e", "exact", "axios"),
    ];
    assert_eq!(got, want);
}

#[test]
fn axios_request_and_call_form_read_method_and_url_from_config() {
    let src = "import axios from \"axios\";\n\
axios.request({ method: \"post\", url: \"/x\" });\n\
axios({ method: \"put\", url: \"/y\" });\n";
    let got = rows_of(src, "a_config");
    let want = vec![
        r("POST", "/x", "exact", "axios"),
        r("PUT", "/y", "exact", "axios"),
    ];
    assert_eq!(got, want);
}

#[test]
fn axios_call_with_an_unresolvable_url_is_skipped() {
    let src = "import axios from \"axios\";\ndeclare const url: string;\naxios.get(url);\n";
    assert_eq!(rows_of(src, "a_unknown"), vec![]);
}

#[test]
fn axios_instance_base_url_is_joined_to_the_path() {
    let src = "import axios from \"axios\";\n\
const api = axios.create({ baseURL: \"/api\" });\n\
const slash = axios.create({ baseURL: \"/v1/\" });\n\
api.get(\"/users\");\n\
slash.post(\"items\");\n";
    let got = rows_of(src, "a_base");
    let want = vec![
        r("GET", "/api/users", "exact", "axios"),
        r("POST", "/v1/items", "exact", "axios"),
    ];
    assert_eq!(got, want);
}

#[test]
fn axios_instance_base_url_can_come_from_a_constant() {
    let src = "import axios from \"axios\";\n\
const BASE = \"/api\";\n\
const api = axios.create({ baseURL: BASE });\n\
api.delete(\"/users\");\n";
    let got = rows_of(src, "a_base_const");
    assert_eq!(got, vec![r("DELETE", "/api/users", "exact", "axios")]);
}

#[test]
fn axios_instance_imported_from_another_file_resolves() {
    let files = [
        (
            "src/client.ts",
            "import axios from \"axios\";\nexport const atsClient = axios.create({ baseURL: \"/api\" });\n",
        ),
        (
            "src/use.ts",
            "import { atsClient } from \"./client\";\natsClient.get(\"/x\");\n",
        ),
    ];
    let got = rows(&files, "a_import");
    assert_eq!(got, vec![r("GET", "/api/x", "exact", "axios")]);
}

#[test]
fn ky_functions_and_call_form_are_found() {
    let src = "import ky from \"ky\";\n\
ky.get(\"/a\");\nky.post(\"/b\");\nky(\"/c\", { method: \"put\" });\n";
    let got = rows_of(src, "k_basic");
    let want = vec![
        r("GET", "/a", "exact", "ky"),
        r("POST", "/b", "exact", "ky"),
        r("PUT", "/c", "exact", "ky"),
    ];
    assert_eq!(got, want);
}

#[test]
fn ky_instance_prefix_url_is_joined_like_a_base_url() {
    let src = "import ky from \"ky\";\n\
const api = ky.create({ prefixUrl: \"api\" });\n\
api.get(\"users\");\n";
    let got = rows_of(src, "k_prefix");
    assert_eq!(got, vec![r("GET", "/api/users", "exact", "ky")]);
}
