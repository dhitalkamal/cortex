// go cross-package resolution: `import "<module>/a"` plus `a.Fn()` in package
// b is a use of a.Fn, and b depends on a. the import path is mapped to a
// directory through the module line of go.mod. real directory, real agent.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_gocp_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

// module example.com/m with internal/a (func Fn) and internal/b (calls a.Fn)
fn fixture(tag: &str) -> PathBuf {
    let root = temp_root(tag);
    write(&root, "go.mod", "module example.com/m\n\ngo 1.22\n");
    write(
        &root,
        "internal/a/a.go",
        "package a\n\nfunc Fn() int { return 1 }\n",
    );
    write(
        &root,
        "internal/b/b.go",
        "package b\n\nimport \"example.com/m/internal/a\"\n\nfunc Run() int { return a.Fn() }\n",
    );
    root
}

#[test]
fn find_usages_lists_the_call_from_another_package() {
    let root = fixture("usages");
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());

    let a = agent
        .id_of(root.join("internal/a/a.go").to_str().unwrap())
        .unwrap();
    let byte = agent.locate(a, "Fn").unwrap();
    let hits: Vec<(String, usize, Option<&str>)> = agent
        .find_usages(a, byte)
        .iter()
        .map(|l| (l.path.replace(root.to_str().unwrap(), ""), l.line, l.kind))
        .collect();
    // the import line binds the package name `a`, not `Fn`, so only the call
    // site is listed
    assert_eq!(hits, vec![("/internal/b/b.go".to_string(), 5, None)]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn callers_include_the_function_calling_across_packages() {
    let root = fixture("callers");
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());

    let a = agent
        .id_of(root.join("internal/a/a.go").to_str().unwrap())
        .unwrap();
    let names: Vec<String> = agent.callers(a, "Fn").into_iter().map(|d| d.name).collect();
    assert_eq!(names, vec!["Run".to_string()]);
    let _ = fs::remove_dir_all(&root);
}

// two packages: a (given source) and b (given source), module example.com/m
fn two_packages(tag: &str, a_src: &str, b_src: &str) -> PathBuf {
    let root = temp_root(tag);
    write(&root, "go.mod", "module example.com/m\n\ngo 1.22\n");
    write(&root, "internal/a/a.go", a_src);
    write(&root, "internal/b/b.go", b_src);
    root
}

fn usage_lines(agent: &Agent, root: &Path, rel: &str, name: &str) -> Vec<(String, usize)> {
    let id = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let byte = agent.locate(id, name).unwrap();
    agent
        .find_usages(id, byte)
        .iter()
        .map(|l| (l.path.replace(root.to_str().unwrap(), ""), l.line))
        .collect()
}

#[test]
fn local_receiver_call_is_not_a_use_of_the_imported_func() {
    let root = two_packages(
        "local_recv",
        "package a\n\nfunc Fn() int { return 1 }\n",
        "package b\n\nimport \"example.com/m/internal/a\"\n\ntype T struct{}\n\nfunc (T) Fn() {}\n\nfunc Run() int {\n\tt := T{}\n\tt.Fn()\n\treturn a.Fn()\n}\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());

    // only the a.Fn() call (line 12), never t.Fn() (line 11)
    assert_eq!(
        usage_lines(&agent, &root, "internal/a/a.go", "Fn"),
        vec![("/internal/b/b.go".to_string(), 12)]
    );
    // the method keeps its own logic: t.Fn() is its only use
    assert_eq!(
        usage_lines(&agent, &root, "internal/b/b.go", "Fn"),
        vec![("/internal/b/b.go".to_string(), 11)]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stdlib_package_call_is_not_a_use_of_a_same_named_project_func() {
    let root = two_packages(
        "stdlib",
        "package a\n\nfunc Println() {}\n",
        "package b\n\nimport \"fmt\"\n\nfunc Run() {\n\tfmt.Println()\n}\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());

    assert_eq!(
        usage_lines(&agent, &root, "internal/a/a.go", "Println"),
        Vec::<(String, usize)>::new()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn aliased_import_call_is_a_use_of_the_func() {
    let root = two_packages(
        "alias",
        "package a\n\nfunc Fn() int { return 1 }\n",
        "package b\n\nimport x \"example.com/m/internal/a\"\n\nfunc Run() int { return x.Fn() }\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());

    assert_eq!(
        usage_lines(&agent, &root, "internal/a/a.go", "Fn"),
        vec![("/internal/b/b.go".to_string(), 5)]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn dependencies_link_the_importing_package_to_the_imported_one() {
    let root = fixture("deps");
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());

    let strip = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|p| p.replace(root.to_str().unwrap(), ""))
            .collect()
    };
    let b = agent
        .id_of(root.join("internal/b/b.go").to_str().unwrap())
        .unwrap();
    let a = agent
        .id_of(root.join("internal/a/a.go").to_str().unwrap())
        .unwrap();
    let on_b = agent.dependencies(b);
    assert_eq!(strip(on_b.depends_on), vec!["/internal/a/a.go".to_string()]);
    let on_a = agent.dependencies(a);
    assert_eq!(
        strip(on_a.depended_by),
        vec!["/internal/b/b.go".to_string()]
    );
    let _ = fs::remove_dir_all(&root);
}
