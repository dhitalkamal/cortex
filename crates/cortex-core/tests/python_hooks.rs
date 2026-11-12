// python methods reached without a visible call: dunder protocol hooks, and
// overrides of a base-class method that the base's callers reach.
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
fn dunder_methods_are_never_unused() {
    let src = "\
class Box:
    def __init__(self):
        pass
    def __repr__(self):
        return 'b'
    def helper(self):
        return 1
";
    assert_eq!(load(src), vec!["unused method `helper`".to_string()]);
}

#[test]
fn subclass_methods_are_not_unused_but_the_base_method_is() {
    let src = "\
class Base:
    def run(self):
        return 1

class Child(Base):
    def run(self):
        return 2
    def extra(self):
        return 3
";
    // Base.run has no override above it and no caller, so it stays flagged;
    // the subclass methods may satisfy a base the graph cannot see
    assert_eq!(load(src), vec!["unused method `run`".to_string()]);
}

#[test]
fn pytest_hooks_in_test_classes_are_not_unused() {
    let src = "\
class TestThing:
    def setup_method(self):
        pass
    def test_it(self):
        pass
    def helper(self):
        pass
";
    assert_eq!(load(src), vec!["unused method `helper`".to_string()]);
}
