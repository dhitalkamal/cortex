// code_graph imports edges for Go: an import of a package under the go.mod
// module is file -> file, one edge per loaded file of the imported package,
// confidence exact, anchored at the opening quote of the path literal.
// stdlib, third-party and unloaded in-module paths produce no edge.
#[path = "common/graph.rs"]
mod graph;

use cortex_agent::Agent;
use graph::{graph as build, pos, E};

const A_GO: &str = "package a\n\nfunc Fn() int { return 1 }\n";

fn project(tag: &str, files: &[(&str, &str)]) -> (Agent, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_cg_go_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let go_mod = ("go.mod", "module example.com/m\n\ngo 1.22\n");
    for (rel, text) in std::iter::once(&go_mod).chain(files.iter()) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    (agent, root)
}

fn import_edges(agent: &Agent, root: &std::path::Path) -> Vec<E> {
    build(agent, root.to_str()).of_kind("imports")
}

fn between(edges: &[E], from: &str, to: &str) -> Vec<E> {
    edges
        .iter()
        .filter(|e| e.from.ends_with(from) && e.to.ends_with(to))
        .cloned()
        .collect()
}

fn check_single(edges: &[E], from: &str, to: &str, quote_at: (usize, usize)) {
    let found = between(edges, from, to);
    assert_eq!(found.len(), 1, "{from} -> {to}: {edges:#?}");
    let e = &found[0];
    assert_eq!(e.conf, "exact", "{e:?}");
    assert!(e.path.ends_with(from), "{e:?}");
    assert_eq!((e.line, e.col), quote_at, "{e:?}");
}

fn single_import_case(tag: &str, import_line: &str) {
    let b = format!("package b\n\n{import_line}\n");
    let (agent, root) = project(tag, &[("internal/a/a.go", A_GO), ("internal/b/b.go", &b)]);
    let edges = import_edges(&agent, &root);
    let _ = std::fs::remove_dir_all(&root);
    let (l, c) = pos(&b, "\"example.com", 0);
    check_single(&edges, "internal/b/b.go", "internal/a/a.go", (l, c));
}

#[test]
fn plain_import_is_a_file_to_file_edge() {
    single_import_case("plain", "import \"example.com/m/internal/a\"");
}

#[test]
fn aliased_import_is_a_file_to_file_edge() {
    single_import_case("alias", "import x \"example.com/m/internal/a\"");
}

#[test]
fn dot_import_is_a_file_to_file_edge() {
    single_import_case("dot", "import . \"example.com/m/internal/a\"");
}

#[test]
fn blank_import_is_a_file_to_file_edge() {
    single_import_case("blank", "import _ \"example.com/m/internal/a\"");
}

#[test]
fn grouped_import_has_one_edge_per_spec() {
    let b = "package b\n\nimport (\n\t\"fmt\"\n\t\"example.com/m/internal/a\"\n\tc \"example.com/m/internal/c\"\n)\n\nvar _ = fmt.Sprint\n";
    let c = "package c\n\nfunc G() int { return 2 }\n";
    let (agent, root) = project(
        "group",
        &[
            ("internal/a/a.go", A_GO),
            ("internal/c/c.go", c),
            ("internal/b/b.go", b),
        ],
    );
    let edges = import_edges(&agent, &root);
    let _ = std::fs::remove_dir_all(&root);
    let (l, col) = pos(b, "\"example.com/m/internal/a\"", 0);
    check_single(&edges, "internal/b/b.go", "internal/a/a.go", (l, col));
    let (l, col) = pos(b, "\"example.com/m/internal/c\"", 0);
    check_single(&edges, "internal/b/b.go", "internal/c/c.go", (l, col));
    let from_b: Vec<_> = edges.iter().filter(|e| e.from.ends_with("b.go")).collect();
    assert_eq!(from_b.len(), 2, "{from_b:#?}");
}

#[test]
fn import_of_a_two_file_package_has_an_edge_to_each_file() {
    let b = "package b\n\nimport \"example.com/m/internal/a\"\n";
    let a2 = "package a\n\nfunc Other() int { return 3 }\n";
    let (agent, root) = project(
        "two",
        &[
            ("internal/a/a.go", A_GO),
            ("internal/a/a2.go", a2),
            ("internal/b/b.go", b),
        ],
    );
    let edges = import_edges(&agent, &root);
    let _ = std::fs::remove_dir_all(&root);
    let (l, c) = pos(b, "\"example", 0);
    check_single(&edges, "internal/b/b.go", "internal/a/a.go", (l, c));
    check_single(&edges, "internal/b/b.go", "internal/a/a2.go", (l, c));
}

#[test]
fn stdlib_third_party_and_unloaded_module_paths_have_no_edge() {
    let b = "package b\n\nimport (\n\t\"fmt\"\n\t\"github.com/x/y\"\n\t\"example.com/m/internal/missing\"\n)\n\nvar _ = fmt.Sprint\n";
    let (agent, root) = project("none", &[("internal/a/a.go", A_GO), ("internal/b/b.go", b)]);
    let edges = import_edges(&agent, &root);
    let _ = std::fs::remove_dir_all(&root);
    let from_b: Vec<_> = edges.iter().filter(|e| e.from.ends_with("b.go")).collect();
    assert!(from_b.is_empty(), "{from_b:#?}");
}

#[test]
fn blank_and_dot_imports_add_no_diagnostics() {
    let b = "package b\n\nimport _ \"example.com/m/internal/a\"\nimport . \"example.com/m/internal/c\"\n";
    let c = "package c\n\nfunc G() int { return 2 }\n";
    let (agent, root) = project(
        "diag",
        &[
            ("internal/a/a.go", A_GO),
            ("internal/c/c.go", c),
            ("internal/b/b.go", b),
        ],
    );
    let diags = agent.diagnostics();
    let _ = std::fs::remove_dir_all(&root);
    assert!(diags.is_empty(), "{diags:#?}");
}
