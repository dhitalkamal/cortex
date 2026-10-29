// go package scope: every go file in one directory shares the package's
// top-level scope without imports, so a helper func, type, var or const
// defined in one file resolves from another file in the same directory, in
// either open order. a same-named def in a different directory, or in a
// non-go file, does not. predeclared identifiers are not handled yet, so
// every assertion filters to messages that mention the names under test.
use cortex_core::Engine;

// open the files in order and return diagnostic messages (graph and engine)
// that mention any of the given names, as a backtick-quoted name
fn about(files: &[(&str, &str)], names: &[&str]) -> Vec<String> {
    let mut engine = Engine::new();
    for (path, src) in files {
        engine.open(path, src);
    }
    let keep = |m: &String| names.iter().any(|n| m.contains(&format!("`{n}`")));
    let mut out: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .filter(keep)
        .collect();
    out.extend(
        engine
            .diagnostics()
            .into_iter()
            .map(|d| d.message)
            .filter(keep),
    );
    // graph and engine report the same problems, so collapse the repeats
    out.sort();
    out.dedup();
    out
}

fn none() -> Vec<String> {
    Vec::new()
}

const HELPER: &str = "func assert(x int) {}\n";
const USER: &str = "func TestX() { assert(1) }\n";

#[test]
fn helper_in_other_test_file_resolves_call_target() {
    let files = [("pkg/a_test.go", HELPER), ("pkg/b_test.go", USER)];
    assert_eq!(about(&files, &["assert"]), none());
}

#[test]
fn helper_in_plain_file_resolves_from_test_file() {
    let files = [("pkg/util.go", HELPER), ("pkg/b_test.go", USER)];
    assert_eq!(about(&files, &["assert"]), none());
}

#[test]
fn use_opened_before_definition_is_clean_once_both_open() {
    let files = [("pkg/b_test.go", USER), ("pkg/a_test.go", HELPER)];
    assert_eq!(about(&files, &["assert"]), none());
}

#[test]
fn type_in_other_file_resolves_as_var_type() {
    let a = "type Store struct{ name string }\n";
    let b = "func f(p *Store) { var s *Store; _ = s; _ = p }\n";
    let files = [("pkg/a.go", a), ("pkg/b.go", b)];
    assert_eq!(about(&files, &["Store"]), none());
}

#[test]
fn type_in_other_file_resolves_as_method_receiver() {
    let a = "type Store struct{ name string }\n";
    let b = "func (s *Store) Name() string { return s.name }\n";
    let files = [("pkg/a.go", a), ("pkg/b.go", b)];
    assert_eq!(about(&files, &["Store"]), none());
}

#[test]
fn receiver_type_resolves_when_use_opens_first() {
    let a = "type Store struct{ name string }\n";
    let b = "func (s *Store) Name() string { return s.name }\n";
    let files = [("pkg/b.go", b), ("pkg/a.go", a)];
    assert_eq!(about(&files, &["Store"]), none());
}

#[test]
fn top_level_var_in_other_file_resolves() {
    let a = "var limit = 10\n";
    let b = "func f() int { return limit }\n";
    let files = [("pkg/a.go", a), ("pkg/b.go", b)];
    assert_eq!(about(&files, &["limit"]), none());
}

#[test]
fn top_level_const_in_other_file_resolves() {
    let a = "const maxRetries = 3\n";
    let b = "func f() int { return maxRetries }\n";
    let files = [("pkg/a.go", a), ("pkg/b.go", b)];
    assert_eq!(about(&files, &["maxRetries"]), none());
}

#[test]
fn same_helper_in_two_files_of_one_package_is_fine() {
    let files = [
        ("pkg/a_test.go", HELPER),
        ("pkg/b_test.go", HELPER),
        ("pkg/c_test.go", USER),
    ];
    assert_eq!(about(&files, &["assert"]), none());
}

// guards: scope is per directory and per language

#[test]
fn def_in_different_directory_does_not_resolve() {
    let files = [("other/c.go", HELPER), ("pkg/b.go", USER)];
    assert_eq!(
        about(&files, &["assert"]),
        vec!["unresolved reference `assert`".to_string()]
    );
}

#[test]
fn type_in_different_directory_does_not_resolve() {
    let a = "type Store struct{ name string }\n";
    let b = "func f(p *Store) { _ = p }\n";
    let files = [("other/a.go", a), ("pkg/b.go", b)];
    assert!(!about(&files, &["Store"]).is_empty());
}

#[test]
fn python_def_in_same_directory_does_not_resolve_for_go() {
    let files = [
        ("pkg/helper.py", "def assert_it(x):\n    pass\n"),
        ("pkg/b.go", "func TestX() { assert_it(1) }\n"),
    ];
    assert!(!about(&files, &["assert_it"]).is_empty());
}
