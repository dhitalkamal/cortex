//! http_routes python robustness: syntax errors, file kinds and the root filter.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

fn app_src(body: &[&str]) -> String {
    let mut lines = vec!["from flask import Flask", "app = Flask(__name__)"];
    lines.extend_from_slice(body);
    src(&lines)
}

#[test]
fn a_syntax_error_in_one_file_does_not_hide_other_files() {
    let good = app_src(&["@app.route(\"/ok\")", "def ok():", "    pass"]);
    let files = [
        ("a.py", "@app.route(\"/x\"\ndef (((:\n"),
        ("b.py", good.as_str()),
    ];
    let got: Vec<String> = rows(&files, "f_syntax").into_iter().map(|r| r.1).collect();
    assert!(got.contains(&"/ok".to_string()), "got {got:?}");
}

#[test]
fn non_python_files_and_files_outside_root_are_ignored() {
    let s = app_src(&["@app.route(\"/x\")", "def x():", "    pass"]);
    let files = [
        ("a/x.py", s.as_str()),
        ("b/y.py", s.as_str()),
        ("notes.txt", s.as_str()),
    ];
    let (agent, root) = load(&files, "f_root");
    let sub = root.join("a");
    let got = agent.http_routes(sub.to_str().unwrap());
    let all = agent.http_routes(root.to_str().unwrap());
    let _ = std::fs::remove_dir_all(&root);
    let paths: Vec<String> = got.iter().map(|r| r.path.clone()).collect();
    assert_eq!(paths, vec![sub.join("x.py").to_str().unwrap().to_string()]);
    assert_eq!(all.len(), 2);
}
