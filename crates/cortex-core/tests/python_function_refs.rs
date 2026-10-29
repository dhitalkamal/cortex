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
    assert!(
        !has_unused(&engine, "helper"),
        "{:?}",
        all_messages(&engine)
    );
}

#[test]
fn file_with_only_a_returned_nested_function_has_no_diagnostics() {
    let mut engine = Engine::new();
    engine.open("m.py", NESTED_RETURNED);
    assert_eq!(all_messages(&engine), Vec::<String>::new());
}

// python functions passed as call arguments count as used.

// checks `name` is not flagged unused on open nor in whole-program mode.
fn assert_not_unused_both_modes(src: &str, name: &str) {
    let mut opened = Engine::new();
    opened.open("m.py", src);
    assert!(
        !has_unused(&opened, name),
        "open: {:?}",
        all_messages(&opened)
    );
    let mut loaded = Engine::new();
    loaded.load_files(vec![("m.py".to_string(), src.to_string())]);
    assert!(
        !has_unused(&loaded, name),
        "load: {:?}",
        all_messages(&loaded)
    );
}

#[test]
fn toplevel_function_passed_as_keyword_arg_is_not_unused() {
    let src = "\
def by_name(x):
    return x

def run(xs):
    return sorted(xs, key=by_name)
";
    assert_not_unused_both_modes(src, "by_name");
}

#[test]
fn nested_function_passed_as_keyword_arg_is_not_unused() {
    let src = "\
def run(xs):
    def by_name(x):
        return x
    return sorted(xs, key=by_name)
";
    assert_not_unused_both_modes(src, "by_name");
}

#[test]
fn toplevel_function_passed_to_method_call_is_not_unused() {
    let src = "\
def handler(msg):
    pass

def attach(page):
    page.on(\"console\", handler)
";
    assert_not_unused_both_modes(src, "handler");
}

#[test]
fn nested_function_passed_to_method_call_is_not_unused() {
    let src = "\
def attach(page):
    def handler(msg):
        pass
    page.on(\"console\", handler)
";
    assert_not_unused_both_modes(src, "handler");
}

#[test]
fn function_passed_as_first_positional_arg_is_not_unused() {
    let src = "\
def work():
    pass

def go(pool):
    pool.submit(work, 1, 2)
";
    assert_not_unused_both_modes(src, "work");
}

#[test]
fn function_passed_to_inner_call_of_nested_call_is_not_unused() {
    let src = "\
def by_name(x):
    return x

def run(xs):
    return list(sorted(xs, key=by_name))
";
    assert_not_unused_both_modes(src, "by_name");
}

#[test]
fn function_passed_in_tuple_arg_is_not_unused() {
    let src = "\
def cb():
    pass

def run(reg):
    reg.add((cb, 1))
";
    assert_not_unused_both_modes(src, "cb");
}

#[test]
fn function_passed_as_star_arg_is_not_unused() {
    let src = "\
def cb():
    pass

def run(f):
    f(*cb)
";
    assert_not_unused_both_modes(src, "cb");
}

#[test]
fn function_never_referenced_is_still_unused() {
    let src = "\
def run(xs):
    def used(x):
        return x
    def orphan():
        pass
    return sorted(xs, key=used)
";
    let mut engine = Engine::new();
    engine.load_files(vec![("m.py".to_string(), src.to_string())]);
    assert!(has_unused(&engine, "orphan"), "{:?}", all_messages(&engine));
    assert!(!has_unused(&engine, "used"), "{:?}", all_messages(&engine));
}
