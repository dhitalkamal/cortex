//! shared loader and row helpers for the http_calls_* integration tests.
#![allow(dead_code)]
use cortex_agent::{Agent, HttpCall};
use std::fs;
use std::path::PathBuf;

pub type Row = (String, String, &'static str, String);

pub fn load(files: &[(&str, &str)], tag: &str) -> (Agent, PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_http_{}_{tag}", std::process::id()));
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

pub fn full(files: &[(&str, &str)], tag: &str) -> (Vec<HttpCall>, PathBuf) {
    let (agent, root) = load(files, tag);
    let got = agent.http_calls(root.to_str().unwrap());
    (got, root)
}

fn row(c: &HttpCall) -> Row {
    (
        c.method.clone(),
        c.path_template.clone(),
        c.confidence,
        c.client.clone(),
    )
}

// (method, template, confidence, client) of every call found in the files
pub fn rows(files: &[(&str, &str)], tag: &str) -> Vec<Row> {
    let (got, root) = full(files, tag);
    let _ = fs::remove_dir_all(root);
    got.iter().map(row).collect()
}

pub fn rows_of(src: &str, tag: &str) -> Vec<Row> {
    rows(&[("src/a.ts", src)], tag)
}

pub fn r(m: &str, t: &str, c: &'static str, client: &str) -> Row {
    (m.to_string(), t.to_string(), c, client.to_string())
}
