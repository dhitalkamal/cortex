// guard: python functions that are never referenced are still reported as
// unused. in open mode only nested (scoped) functions are reported; top-level
// functions are reported only in whole-program mode (load_files), and only when
// private (leading underscore), since public names count as exported api.
use cortex_core::Engine;

// every diagnostic message, for whole-value assertions
fn all_messages(engine: &Engine) -> Vec<String> {
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn opened(src: &str) -> Engine {
    let mut engine = Engine::new();
    engine.open("m.py", src);
    engine
}

fn loaded(src: &str) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(vec![("m.py".to_string(), src.to_string())]);
    engine
}

#[test]
fn unreferenced_nested_function_is_flagged_on_open() {
    let src = "\
def outer():
    def dead():
        pass
    return 1
";
    assert_eq!(
        all_messages(&opened(src)),
        vec!["unused function `dead`".to_string()]
    );
}

#[test]
fn unreferenced_toplevel_function_is_flagged_and_referenced_ones_are_not() {
    let src = "\
def _dead():
    pass

def _returned():
    pass

def _passed():
    pass

def _stored():
    pass

def pick(run):
    run(_passed)
    table = {'k': _stored}
    return _returned
";
    assert_eq!(
        all_messages(&loaded(src)),
        vec!["unused function `_dead`".to_string()]
    );
}

#[test]
fn mixed_nested_functions_flag_exactly_the_unreferenced_ones() {
    let src = "\
def outer(run):
    def dead_a():
        pass
    def returned():
        pass
    def dead_b():
        pass
    def passed():
        pass
    run(passed)
    return returned
";
    let mut got = all_messages(&opened(src));
    got.sort();
    assert_eq!(
        got,
        vec![
            "unused function `dead_a`".to_string(),
            "unused function `dead_b`".to_string(),
        ]
    );
}

#[test]
fn unused_function_is_flagged_despite_lookalike_write_names() {
    let src = "\
def outer(f):
    def write():
        pass
    f.write(1)
    label = 'write'
    return label
";
    assert_eq!(
        all_messages(&opened(src)),
        vec!["unused function `write`".to_string()]
    );
}
