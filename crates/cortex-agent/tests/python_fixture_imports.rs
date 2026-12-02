// a pytest fixture reaches a test parameter through three routes: the
// parameter's own file, a conftest.py at or above its directory, or an import
// of the fixture into the test module. a fixture in an unrelated sibling test
// file stays unreachable. the parameter itself stays a local binding, so goto
// on it never leaves the function's own file.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all};

type Hit = (String, usize);

const FIXTURES: &str = "import pytest\n\n\n@pytest.fixture\ndef project():\n    return 2\n";

fn hit(path: &str, line: usize) -> Hit {
    (path.to_string(), line)
}

/// usages of the `project` def in `def_file`, from every file.
fn usages(files: &[(&str, &str)], def_file: &str) -> Vec<Hit> {
    let agent = open_all(files);
    let id = agent.id_of(def_file).unwrap();
    let byte = agent.locate(id, "project").unwrap();
    agent
        .find_usages(id, byte)
        .into_iter()
        .map(|l| (l.path, l.line))
        .collect()
}

/// usages of the def that sit in `from_file`.
fn usages_in(files: &[(&str, &str)], def_file: &str, from_file: &str) -> Vec<Hit> {
    usages(files, def_file)
        .into_iter()
        .filter(|h| h.0 == from_file)
        .collect()
}

/// goto at the first occurrence of `needle` in `file`.
fn goto(files: &[(&str, &str)], file: &str, needle: &str) -> Vec<Hit> {
    let agent = open_all(files);
    let id = agent.id_of(file).unwrap();
    let src = files.iter().find(|(p, _)| *p == file).unwrap().1;
    let byte = src.find(needle).unwrap();
    agent
        .goto_definition(id, byte)
        .into_iter()
        .map(|l| (l.path, l.line))
        .collect()
}

/// graph edges (not "contains") from nodes of `from` into nodes of `to`.
fn edges(files: &[(&str, &str)], from: &str, to: &str) -> Vec<(String, String)> {
    let agent = open_all(files);
    let g = build(&agent, None);
    let file_of = |id: &str| id.split('#').next().unwrap().to_string();
    g.edges()
        .into_iter()
        .filter(|e| e.kind != "contains" && file_of(&e.from) == from && file_of(&e.to) == to)
        .map(|e| (e.from, e.to))
        .collect()
}

const IMPORTING: &str =
    "from fixtures import project\n\n\ndef test_x(project):\n    assert project\n";

#[test]
fn an_imported_fixture_links_to_the_test_parameter() {
    let files = [
        ("tests/test_a.py", IMPORTING),
        ("tests/fixtures.py", FIXTURES),
    ];
    let got = usages_in(&files, "tests/fixtures.py", "tests/test_a.py");
    assert!(
        got.contains(&hit("tests/test_a.py", 4)),
        "parameter usage missing: {got:?}"
    );
}

#[test]
fn an_imported_fixture_has_a_graph_edge_from_the_test_module() {
    let files = [
        ("tests/test_a.py", IMPORTING),
        ("tests/fixtures.py", FIXTURES),
    ];
    let got = edges(&files, "tests/test_a.py", "tests/fixtures.py");
    assert!(!got.is_empty(), "no edge test_a -> fixtures");
}

#[test]
fn goto_on_an_imported_fixture_parameter_stays_on_the_parameter() {
    let files = [
        ("tests/test_a.py", IMPORTING),
        ("tests/fixtures.py", FIXTURES),
    ];
    assert_eq!(
        goto(&files, "tests/test_a.py", "project):"),
        vec![hit("tests/test_a.py", 4)]
    );
}

#[test]
fn a_root_conftest_fixture_reaches_a_nested_test_parameter() {
    let c = "def test_c(project):\n    assert project\n";
    let files = [("conftest.py", FIXTURES), ("tests/sub/test_c.py", c)];
    assert_eq!(
        usages_in(&files, "conftest.py", "tests/sub/test_c.py"),
        vec![hit("tests/sub/test_c.py", 1)]
    );
}

#[test]
fn a_fixture_in_an_unrelated_sibling_test_file_does_not_reach() {
    let a = "def test_x(project):\n    assert project\n";
    let files = [("tests/test_a.py", a), ("tests/test_b.py", FIXTURES)];
    assert_eq!(
        usages_in(&files, "tests/test_b.py", "tests/test_a.py"),
        vec![]
    );
}

#[test]
fn a_same_file_fixture_links_to_its_parameter() {
    let a = "import pytest\n\n\n@pytest.fixture\ndef project():\n    return 1\n\n\ndef test_x(project):\n    assert project\n";
    let files = [("tests/test_a.py", a)];
    let got = usages_in(&files, "tests/test_a.py", "tests/test_a.py");
    assert!(
        got.contains(&hit("tests/test_a.py", 9)),
        "parameter usage missing: {got:?}"
    );
}
