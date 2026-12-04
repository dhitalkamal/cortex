// a decorator hands the function to something cortex cannot see (a router,
// the pytest collector, a registry), so a decorated def is reached the way a
// rust `#[test]` item is. undecorated twins stay flagged.
use cortex_core::Engine;

fn load(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![("m.py".to_string(), src.to_string())]);
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn decorated_nested_function_is_not_unused() {
    let src = "\
def create_app(app):
    @app.route('/')
    def index():
        return 'hi'
    def dead():
        pass
    return app
";
    assert_eq!(load(src), vec!["unused function `dead`".to_string()]);
}

#[test]
fn decorated_private_toplevel_function_is_not_unused() {
    let src = "\
import pytest

@pytest.fixture
def _client():
    return 1

def _dead():
    return 2
";
    assert_eq!(load(src), vec!["unused function `_dead`".to_string()]);
}

#[test]
fn decorated_nested_class_is_not_unused() {
    let src = "\
import dataclasses

def build():
    @dataclasses.dataclass
    class Row:
        a: int
    class Dead:
        pass
";
    assert_eq!(load(src), vec!["unused class `Dead`".to_string()]);
}

#[test]
fn decorated_method_is_not_unused() {
    let src = "\
class View:
    @property
    def size(self):
        return 1

    def helper(self):
        return 2
";
    assert_eq!(load(src), vec!["unused method `helper`".to_string()]);
}
