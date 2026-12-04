// a member use (`recv.name`) that resolves into another file adds a module
// dependency edge, same as a plain reference does. real directories, real agent.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_memdeps_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn rel_paths(root: &Path, v: Vec<String>) -> Vec<String> {
    v.into_iter()
        .map(|p| p.replace(root.to_str().unwrap(), ""))
        .collect()
}

// (depends_on, depended_by) of one file, paths relative to root
fn edges(agent: &Agent, root: &Path, rel: &str) -> (Vec<String>, Vec<String>) {
    let id = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let d = agent.dependencies(id);
    (
        rel_paths(root, d.depends_on),
        rel_paths(root, d.depended_by),
    )
}

// the depends-on line of the named module block
fn deps_line(map: &str, module: &str) -> String {
    let header = format!("module {module}");
    let mut lines = map.lines().skip_while(|l| *l != header);
    lines
        .find(|l| l.starts_with("depends on:"))
        .unwrap_or_else(|| panic!("no depends line for {module}: {map}"))
        .to_string()
}

#[test]
fn go_codemap_lists_the_imported_package_as_a_dependency() {
    let root = scratch("gomap");
    put(&root, "go.mod", "module example.com/m\n\ngo 1.22\n");
    put(
        &root,
        "internal/a/a.go",
        "package a\n\nfunc Fn() int { return 1 }\n",
    );
    put(
        &root,
        "internal/b/b.go",
        "package b\n\nimport \"example.com/m/internal/a\"\n\nfunc Run() int { return a.Fn() }\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let map = agent.codemap(root.to_str().unwrap());
    assert_eq!(
        deps_line(&map, "internal/b"),
        "depends on: internal/a",
        "{map}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn typescript_namespace_member_call_adds_a_dependency_edge() {
    let root = scratch("ts");
    put(&root, "a.ts", "export function helper() { return 1; }\n");
    put(
        &root,
        "b.ts",
        "import * as ns from \"./a\";\nexport function run() { return ns.helper(); }\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert_eq!(
        edges(&agent, &root, "b.ts"),
        (vec!["/a.ts".to_string()], Vec::<String>::new())
    );
    assert_eq!(
        edges(&agent, &root, "a.ts"),
        (Vec::<String>::new(), vec!["/b.ts".to_string()])
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rust_method_call_on_a_typed_receiver_adds_a_dependency_edge() {
    let root = scratch("rs");
    put(
        &root,
        "src/a.rs",
        "pub struct S;\nimpl S {\n    pub fn go(&self) {}\n}\n",
    );
    put(
        &root,
        "src/b.rs",
        "use crate::a::S;\nfn run(s: S) {\n    s.go();\n}\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert_eq!(
        edges(&agent, &root, "src/b.rs"),
        (vec!["/src/a.rs".to_string()], Vec::<String>::new())
    );
    assert_eq!(
        edges(&agent, &root, "src/a.rs"),
        (Vec::<String>::new(), vec!["/src/b.rs".to_string()])
    );
    let _ = fs::remove_dir_all(&root);
}
