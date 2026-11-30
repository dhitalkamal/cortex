//! shared loader and pick helpers for the http_links_* integration tests.
#![allow(dead_code)]
use cortex_agent::{Agent, HttpCall, HttpLink, HttpLinks, HttpRoute};
use std::fs;

/// a temp project directory, removed when dropped; `root` is its path.
pub struct Dir {
    pub root: String,
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub const EXPRESS: [&str; 2] = ["import express from \"express\";", "const app = express();"];

/// joins source lines with explicit newlines, so indentation is never stripped.
pub fn src(lines: &[&str]) -> String {
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

/// an express source file: the import header, then `body`.
pub fn express(body: &[&str]) -> String {
    let mut lines: Vec<&str> = EXPRESS.to_vec();
    lines.extend_from_slice(body);
    src(&lines)
}

pub fn load(files: &[(&str, &str)], tag: &str) -> (Agent, Dir) {
    let root = std::env::temp_dir().join(format!("cortex_links_{}_{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in files {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let mut agent = Agent::new();
    let root = root.to_str().unwrap().to_string();
    agent.load_project(&root);
    (agent, Dir { root })
}

/// the call with this method and template found in a file ending in `file`.
pub fn call(agent: &Agent, dir: &Dir, file: &str, method: &str, tmpl: &str) -> HttpCall {
    let all = agent.http_calls(&dir.root);
    let hit = all
        .iter()
        .find(|c| c.path.ends_with(file) && c.method == method && c.path_template == tmpl);
    hit.unwrap_or_else(|| panic!("no call {method} {tmpl} in {file}: {all:?}"))
        .clone()
}

/// the route with this method and template found in a file ending in `file`.
pub fn route(agent: &Agent, dir: &Dir, file: &str, method: &str, tmpl: &str) -> HttpRoute {
    let all = agent.http_routes(&dir.root);
    let hit = all
        .iter()
        .find(|r| r.path.ends_with(file) && r.method == method && r.path_template == tmpl);
    hit.unwrap_or_else(|| panic!("no route {method} {tmpl} in {file}: {all:?}"))
        .clone()
}

pub fn lk(call: &HttpCall, route: &HttpRoute, confidence: &'static str) -> HttpLink {
    HttpLink {
        call: call.clone(),
        route: route.clone(),
        confidence,
    }
}

pub fn none() -> HttpLinks {
    HttpLinks {
        links: vec![],
        unmatched_calls: vec![],
        unmatched_routes: vec![],
    }
}
