//! shared loader and row helpers for the http_routes_* integration tests.
#![allow(dead_code)]
use cortex_agent::{Agent, HttpRoute};
use std::fs;
use std::path::PathBuf;

pub type Row = (String, String, Option<String>, String);

/// joins source lines with explicit newlines, so indentation is never stripped.
pub fn src(lines: &[&str]) -> String {
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

pub fn load(files: &[(&str, &str)], tag: &str) -> (Agent, PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_routes_{}_{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in files {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    (agent, root)
}

pub fn full(files: &[(&str, &str)], tag: &str) -> (Vec<HttpRoute>, PathBuf) {
    let (agent, root) = load(files, tag);
    let got = agent.http_routes(root.to_str().unwrap());
    (got, root)
}

fn row(r: &HttpRoute) -> Row {
    (
        r.method.clone(),
        r.path_template.clone(),
        r.handler.as_ref().map(|h| h.name.clone()),
        r.framework.clone(),
    )
}

/// (method, template, handler name, framework) of every route in the files.
pub fn rows(files: &[(&str, &str)], tag: &str) -> Vec<Row> {
    let (got, root) = full(files, tag);
    let _ = fs::remove_dir_all(root);
    got.iter().map(row).collect()
}

pub fn rows_of(source: &str, tag: &str) -> Vec<Row> {
    rows(&[("src/a.ts", source)], tag)
}

pub fn rr(m: &str, t: &str, h: Option<&str>, fw: &str) -> Row {
    (
        m.to_string(),
        t.to_string(),
        h.map(str::to_string),
        fw.to_string(),
    )
}
