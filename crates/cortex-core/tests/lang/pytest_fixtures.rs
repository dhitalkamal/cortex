// a pytest fixture is used by every test (or fixture) parameter of the same
// name in its directory subtree.
use cortex_core::Engine;

fn engine(files: &[(&str, &str)]) -> Engine {
    let mut e = Engine::new();
    e.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    e
}

fn fixture_uses(e: &Engine, file: &str, name: &str) -> usize {
    let id = e.id_of(file).unwrap();
    let def = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == name)
        .unwrap();
    e.graph().use_count(&def)
}

const CONFTEST: &str = "\
import pytest

@pytest.fixture
def httpbin():
    return 1

@pytest.fixture(scope='session')
def server(httpbin):
    return 2

def helper():
    return 3
";

#[test]
fn fixture_is_used_by_test_and_fixture_parameters_below_it() {
    let test = "def test_get(httpbin, server):\n    assert httpbin\n\nclass TestX:\n    def test_m(self, httpbin):\n        pass\n";
    let e = engine(&[
        ("tests/conftest.py", CONFTEST),
        ("tests/sub/test_a.py", test),
    ]);
    // test_get, TestX.test_m, and the `server` fixture's own parameter
    assert_eq!(fixture_uses(&e, "tests/conftest.py", "httpbin"), 3);
    assert_eq!(fixture_uses(&e, "tests/conftest.py", "server"), 1);
}

#[test]
fn fixture_is_not_used_outside_its_subtree_or_by_plain_functions() {
    let other = "def test_get(httpbin):\n    pass\n";
    let plain = "def build(httpbin):\n    pass\n";
    let e = engine(&[
        ("tests/conftest.py", CONFTEST),
        ("elsewhere/test_b.py", other),
        ("tests/util.py", plain),
    ]);
    assert_eq!(
        fixture_uses(&e, "tests/conftest.py", "httpbin"),
        1 /* server */
    );
}

#[test]
fn undecorated_function_is_not_a_fixture() {
    let test = "def test_get(helper):\n    pass\n";
    let e = engine(&[("tests/conftest.py", CONFTEST), ("tests/test_a.py", test)]);
    assert_eq!(fixture_uses(&e, "tests/conftest.py", "helper"), 0);
}
