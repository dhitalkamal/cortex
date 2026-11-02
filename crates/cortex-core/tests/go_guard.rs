// go guard round: real problems are still reported after the false-positive
// fixes (params, locals, imports, package scope, predeclared names), and
// package scope is keyed by the raw parent directory, and a bare call never
// resolves to a method. whole message vectors are asserted, graph and engine
// alike.
use cortex_core::Engine;

// all messages from graph and engine, sorted and deduped
fn collect(engine: &Engine) -> Vec<String> {
    let mut out: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    out.extend(engine.diagnostics().into_iter().map(|d| d.message));
    out.sort();
    out.dedup();
    out
}

fn all(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    for (path, src) in files {
        engine.open(path, src);
    }
    collect(&engine)
}

fn msgs(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

// a realistic function that only uses params, locals, imports and builtins
const CLEAN: &str = "import \"strings\"\n\
func clean(s string, n int) []string {\n\
    parts := strings.Split(s, \",\")\n\
    out := make([]string, 0, len(parts))\n\
    for i, p := range parts {\n\
        if i < n {\n\
            out = append(out, p)\n\
        }\n\
    }\n\
    return out\n\
}\n";

#[test]
fn clean_function_has_no_diagnostics() {
    assert_eq!(all(&[("a.go", CLEAN)]), none());
}

#[test]
fn undefined_call_target_is_reported() {
    let src = format!("{CLEAN}func g() {{ frobnicate() }}\n");
    assert_eq!(
        all(&[("a.go", &src)]),
        msgs(&["unresolved reference `frobnicate`"])
    );
}

#[test]
fn undefined_return_value_is_reported() {
    let src = format!("{CLEAN}func g() int {{ return ghost }}\n");
    assert_eq!(
        all(&[("a.go", &src)]),
        msgs(&["unresolved reference `ghost`"])
    );
}

#[test]
fn undefined_selector_base_is_reported() {
    let src = format!("{CLEAN}func g() int {{ return ghost.X }}\n");
    assert_eq!(
        all(&[("a.go", &src)]),
        msgs(&["unresolved reference `ghost`"])
    );
}

#[test]
fn undefined_var_type_is_reported() {
    let src = "func g() { var c Foo; _ = c }\n";
    assert_eq!(all(&[("a.go", src)]), msgs(&["unresolved type `Foo`"]));
}

#[test]
fn undefined_param_type_is_reported() {
    let src = "func f(x Foo) { _ = x }\n";
    assert_eq!(all(&[("a.go", src)]), msgs(&["unresolved type `Foo`"]));
}

#[test]
fn name_in_other_directory_is_not_resolved() {
    let files = [
        ("other/c.go", "func helper() {}\n"),
        ("pkg/b.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), msgs(&["unresolved reference `helper`"]));
}

#[test]
fn import_binds_only_package_name_not_members() {
    let files = [
        ("other/c.go", "package other\nfunc helper() {}\n"),
        (
            "pkg/b.go",
            "import \"x/other\"\nfunc g() { other.helper(); helper() }\n",
        ),
    ];
    assert_eq!(all(&files), msgs(&["unresolved reference `helper`"]));
}

#[test]
fn unimported_package_use_is_reported() {
    let src = "func g(s string) { strings.Split(s, \",\") }\n";
    assert_eq!(
        all(&[("a.go", src)]),
        msgs(&["unresolved reference `strings`"])
    );
}

// known gap 5a: directory keys must be the raw parent directory
#[test]
fn src_segment_does_not_merge_different_packages() {
    let files = [
        ("a/src/x.go", "func helper() {}\n"),
        ("b/src/y.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), msgs(&["unresolved reference `helper`"]));
}

#[test]
fn root_and_src_dirs_do_not_share_scope() {
    let files = [
        ("x.go", "func helper() {}\n"),
        ("src/y.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), msgs(&["unresolved reference `helper`"]));
}

// known gap 5b: a bare call never resolves to a method
#[test]
fn bare_call_does_not_resolve_to_method_in_other_file() {
    let files = [
        ("pkg/a.go", "type T struct{}\nfunc (t T) helper() {}\n"),
        ("pkg/b.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), msgs(&["unresolved reference `helper`"]));
}

// positive guards
#[test]
fn sibling_helper_still_resolves() {
    let files = [
        ("pkg/a.go", "func helper() {}\n"),
        ("pkg/b.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), none());
}

#[test]
fn nested_dirs_without_src_still_share_scope() {
    let files = [
        ("a/b/x.go", "func helper() {}\n"),
        ("a/b/y.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), none());
}

#[test]
fn src_dir_siblings_still_share_scope() {
    let files = [
        ("a/src/x.go", "func helper() {}\n"),
        ("a/src/y.go", "func g() { helper() }\n"),
    ];
    assert_eq!(all(&files), none());
}

#[test]
fn typed_receiver_method_call_still_resolves() {
    let a = "type T struct{}\nfunc (t T) helper() {}\n";
    let b = "func g(t T) { t.helper() }\n";
    let mut engine = Engine::new();
    engine.open("pkg/a.go", a);
    let file = engine.open("pkg/b.go", b);

    let call = b.find("helper").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "helper");
    assert_eq!(target[0].container.as_deref(), Some("T"));
    assert_eq!(collect(&engine), none());
}
