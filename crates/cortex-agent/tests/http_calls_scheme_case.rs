//! http_calls schemes are case-insensitive: HTTP(S) in any case is a call, other schemes are still dropped.
#[path = "common/http.rs"]
mod http;

use cortex_agent::HttpCall;
use http::*;

type Shape = Vec<(String, Option<String>)>;

fn shape(got: &[HttpCall]) -> Shape {
    got.iter()
        .map(|c| (c.path_only().to_string(), c.host.clone()))
        .collect()
}

fn want() -> Shape {
    vec![
        ("/q".to_string(), Some("Up.example.com".to_string())),
        ("/x".to_string(), Some("h".to_string())),
    ]
}

#[test]
fn ts_an_uppercase_http_scheme_still_gives_a_call() {
    let src =
        "fetch(\"HTTPS://Up.example.com/q\");\nfetch(\"Http://h/x\");\nfetch(\"FTP://h/x\");\n";
    let (got, root) = full(&[("src/a.ts", src)], "scheme_case_ts");
    let _ = std::fs::remove_dir_all(root);
    assert_eq!(shape(&got), want());
}

#[test]
fn python_an_uppercase_http_scheme_still_gives_a_call() {
    let src = "import requests\nrequests.get(\"HTTPS://Up.example.com/q\")\nrequests.get(\"Http://h/x\")\nrequests.get(\"FTP://h/x\")\n";
    let (got, root) = full(&[("src/a.py", src)], "scheme_case_py");
    let _ = std::fs::remove_dir_all(root);
    assert_eq!(shape(&got), want());
}
