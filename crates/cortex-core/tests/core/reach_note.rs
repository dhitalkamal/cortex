// a definition cortex sees no use of, but that something outside the graph
// reaches, carries a note saying why, so "0 uses" is not read as dead code.
use cortex_core::Engine;

fn note(path: &str, src: &str, name: &str) -> Option<&'static str> {
    let mut e = Engine::new();
    e.load_files(vec![(path.to_string(), src.to_string())]);
    let d = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap();
    e.graph().reach_note(&d)
}

#[test]
fn rust_attribute_and_main() {
    let src = "#[test]\nfn t() {}\nfn main() {}\nfn plain() {}\n";
    assert_eq!(note("src/m.rs", src, "t"), Some("attribute"));
    assert_eq!(note("src/m.rs", src, "main"), Some("entry point"));
    assert_eq!(note("src/m.rs", src, "plain"), None);
}

#[test]
fn python_decorated_hook_and_test() {
    let src = "\
@route
def view():
    pass

class A(Base):
    def __init__(self):
        pass
    def run(self):
        pass

def test_it():
    pass

def plain():
    pass
";
    assert_eq!(note("m.py", src, "view"), Some("decorated"));
    assert_eq!(note("m.py", src, "__init__"), Some("hook"));
    assert_eq!(note("m.py", src, "run"), Some("decorated or override"));
    assert_eq!(note("m.py", src, "test_it"), Some("test"));
    assert_eq!(note("m.py", src, "plain"), Some("exported"));
}

#[test]
fn go_entry_points() {
    let src =
        "package p\nfunc TestX() {}\nfunc BenchmarkY() {}\nfunc init() {}\nfunc Helper() {}\n";
    assert_eq!(note("p/a.go", src, "TestX"), Some("entry point"));
    assert_eq!(note("p/a.go", src, "BenchmarkY"), Some("entry point"));
    assert_eq!(note("p/a.go", src, "init"), Some("entry point"));
    assert_eq!(note("p/a.go", src, "Helper"), Some("exported"));
}

#[test]
fn rust_declared_module_is_noted() {
    let src = "mod request_parts;\nfn main() {}\n";
    assert_eq!(note("src/main.rs", src, "request_parts"), Some("declared"));
}
