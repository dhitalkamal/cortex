// a python function parameter is a local binding: the parameter in the
// signature and every use of it in the body stay in the function's own file,
// never reaching a same-named def or fixture in another file. find_usages of
// that other def has no usage from the function's file, and the code graph
// has no edge into it.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all};

type Hit = (String, usize);

const OTHER: &str = "@pytest.fixture\ndef project():\n    return 2\n";

fn own(line: usize) -> Vec<Hit> {
    vec![("tests/test_a.py".to_string(), line)]
}

/// goto at the start of the first occurrence of `needle` in test_a.py.
fn goto(src: &str, needle: &str) -> Vec<Hit> {
    let files = [("tests/test_a.py", src), ("tests/test_b.py", OTHER)];
    let agent = open_all(&files);
    let id = agent.id_of("tests/test_a.py").unwrap();
    let byte = src.find(needle).unwrap();
    agent
        .goto_definition(id, byte)
        .into_iter()
        .map(|l| (l.path, l.line))
        .collect()
}

/// usages of test_b's `project` def that sit in test_a.py.
fn usages_from_a(src: &str) -> Vec<Hit> {
    let files = [("tests/test_a.py", src), ("tests/test_b.py", OTHER)];
    let agent = open_all(&files);
    let id = agent.id_of("tests/test_b.py").unwrap();
    let byte = agent.locate(id, "project").unwrap();
    agent
        .find_usages(id, byte)
        .into_iter()
        .filter(|l| l.path == "tests/test_a.py")
        .map(|l| (l.path, l.line))
        .collect()
}

/// graph edges from any node in test_a.py into a node of test_b.py.
fn edges_a_to_b(src: &str) -> Vec<(String, String)> {
    let files = [("tests/test_a.py", src), ("tests/test_b.py", OTHER)];
    let agent = open_all(&files);
    let g = build(&agent, None);
    let file_of = |id: &str| id.split('#').next().unwrap().to_string();
    g.edges()
        .into_iter()
        .filter(|e| e.kind != "contains" && file_of(&e.from) == "tests/test_a.py")
        .filter(|e| file_of(&e.to) == "tests/test_b.py")
        .map(|e| (e.from, e.to))
        .collect()
}

/// the whole vector for one layout: goto on the signature parameter (`sig`)
/// and on the body use (`body`), usages of the other def, graph edges.
fn check(src: &str, sig: &str, body: &str, def_line: usize) {
    assert_eq!(goto(src, sig), own(def_line), "signature");
    assert_eq!(goto(src, body), own(def_line), "body use");
    assert_eq!(usages_from_a(src), vec![], "usages");
    assert_eq!(edges_a_to_b(src), vec![], "edges");
}

#[test]
fn a_parameter_beside_a_local_fixture_stays_local() {
    let a = "@pytest.fixture\ndef project():\n    return 1\n\n\ndef test_x(project):\n    assert project\n";
    check(a, "project):", "project\n", 6);
}

#[test]
fn a_parameter_with_no_local_fixture_ignores_another_files_def() {
    let a = "def test_x(project):\n    assert project\n";
    check(a, "project):", "project\n", 1);
}

#[test]
fn an_async_function_parameter_stays_local() {
    let a = "async def test_x(project):\n    assert project\n";
    check(a, "project):", "project\n", 1);
}

#[test]
fn an_annotated_default_parameter_stays_local() {
    let a = "def test_x(project: Project = None):\n    assert project\n";
    check(a, "project:", "project\n", 1);
}

#[test]
fn a_keyword_only_parameter_stays_local() {
    let a = "def test_x(a, *, project):\n    assert project\n";
    check(a, "project):", "project\n", 1);
}

#[test]
fn a_star_args_parameter_stays_local() {
    let a = "def test_x(*project, **extra):\n    assert project\n";
    check(a, "project,", "project\n", 1);
}

#[test]
fn a_double_star_kwargs_parameter_stays_local() {
    let a = "def test_x(*extra, **project):\n    assert project\n";
    check(a, "project)", "project\n", 1);
}

#[test]
fn a_lambda_parameter_stays_local() {
    let a = "f = lambda project: project + 1\n";
    assert_eq!(goto(a, "project +"), own(1), "body use");
    assert_eq!(usages_from_a(a), vec![], "usages");
    assert_eq!(edges_a_to_b(a), vec![], "edges");
}

#[test]
fn a_comprehension_variable_stays_local() {
    let a = "xs = [project for project in range(3)]\n";
    assert_eq!(goto(a, "project for"), own(1), "element use");
    assert_eq!(usages_from_a(a), vec![], "usages");
    assert_eq!(edges_a_to_b(a), vec![], "edges");
}
