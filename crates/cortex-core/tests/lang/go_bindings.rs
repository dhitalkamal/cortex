// go parameter and receiver bindings: names declared in a function signature
// bind in that function's body only, so using them is not an unresolved
// reference. predeclared identifiers (int, string, len, error) are not handled
// yet, so every assertion here filters to messages that mention the specific
// parameter names under test instead of asserting the whole diagnostic list.
use cortex_core::Engine;

// open a go file and return the diagnostic messages that mention any of
// the given names (as a backtick-quoted name)
fn about(src: &str, names: &[&str]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("x.go", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .filter(|m| names.iter().any(|n| m.contains(&format!("`{n}`"))))
        .collect()
}

#[test]
fn receiver_and_param_bind_in_method_body() {
    let src = "type Store struct{ name string }\n\
func (s *Store) Get(id string) string { return s.name + id }\n";
    assert_eq!(about(src, &["s", "id"]), Vec::<String>::new());
}

#[test]
fn value_receiver_binds_in_method_body() {
    let src = "type Store struct{ name string }\n\
func (s Store) Name() string { return s.name }\n";
    assert_eq!(about(src, &["s"]), Vec::<String>::new());
}

#[test]
fn variadic_param_binds_in_body() {
    let src = "func g(v []int) int { return 0 }\n\
func f(xs ...int) int { return g(xs) }\n";
    assert_eq!(about(src, &["xs"]), Vec::<String>::new());
}

#[test]
fn names_sharing_one_type_all_bind() {
    let src = "func add(a, b int) int { return add(a, b) }\n";
    assert_eq!(about(src, &["a", "b"]), Vec::<String>::new());
}

#[test]
fn named_results_bind_in_body() {
    let src = "func f() (n int, err error) { n = 1; return n, err }\n";
    assert_eq!(about(src, &["n", "err"]), Vec::<String>::new());
}

#[test]
fn func_literal_param_binds_in_literal_body() {
    let src = "func f(h func(int) int) {\n\
\th(func(x int) int { return x }(1))\n\
}\n";
    assert_eq!(about(src, &["x"]), Vec::<String>::new());
}

#[test]
fn param_of_another_function_is_still_unresolved() {
    // `a` is a parameter of f only, so the use inside h is a real problem
    let src = "func f(a int) int { return a }\n\
func h() int { return a }\n";
    assert_eq!(
        about(src, &["a"]),
        vec!["unresolved reference `a`".to_string()]
    );
}
