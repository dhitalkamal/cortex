// python functions referenced by name (returned, not called) count as used,
// so no unused-function diagnostic is raised for them.
use cortex_core::Engine;

// true if some diagnostic flags `name` as unused (backticked to avoid
// matching the substring "used" in unrelated names).
fn has_unused(engine: &Engine, name: &str) -> bool {
    let needle = format!("`{name}`");
    engine
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("unused") && d.message.contains(&needle))
}

// every diagnostic message, for whole-value assertions
fn all_messages(engine: &Engine) -> Vec<String> {
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

const NESTED_RETURNED: &str = "\
def _writer(path):
    def write(kind, **fields):
        pass
    return write
";

#[test]
fn nested_function_returned_by_name_is_not_unused_on_open() {
    let mut engine = Engine::new();
    engine.open("m.py", NESTED_RETURNED);
    assert!(!has_unused(&engine, "write"), "{:?}", all_messages(&engine));
}

#[test]
fn nested_function_returned_by_name_is_not_unused_in_whole_program_mode() {
    let mut engine = Engine::new();
    engine.load_files(vec![("m.py".to_string(), NESTED_RETURNED.to_string())]);
    assert!(!has_unused(&engine, "write"), "{:?}", all_messages(&engine));
}

#[test]
fn toplevel_function_returned_by_name_is_not_unused() {
    let src = "\
def helper():
    pass

def pick():
    return helper
";
    let mut engine = Engine::new();
    engine.load_files(vec![("m.py".to_string(), src.to_string())]);
    assert!(!has_unused(&engine, "helper"), "{:?}", all_messages(&engine));
}

#[test]
fn file_with_only_a_returned_nested_function_has_no_diagnostics() {
    let mut engine = Engine::new();
    engine.open("m.py", NESTED_RETURNED);
    assert_eq!(all_messages(&engine), Vec::<String>::new());
}
