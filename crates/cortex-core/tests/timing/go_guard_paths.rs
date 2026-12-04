// go package scope key is path-form independent: `./a/x.go` and `a/y.go` are
// the same directory, and so are backslash paths. different directories
// (including same-named subdirs under different parents) never share scope,
// so the helper stays unresolved there. assertions filter to messages that
// mention `helper`, graph and engine alike.
use cortex_core::Engine;

// open the files in order, return deduped messages that mention `helper`
fn about_helper(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    for (path, src) in files {
        engine.open(path, src);
    }
    let mut out: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    out.extend(engine.diagnostics().into_iter().map(|d| d.message));
    out.retain(|m| m.contains("`helper`"));
    out.sort();
    out.dedup();
    out
}

fn none() -> Vec<String> {
    Vec::new()
}

fn unresolved() -> Vec<String> {
    vec!["unresolved reference `helper`".to_string()]
}

// x.go calls the helper that y.go defines
const CALLER: &str = "func run() { helper() }\n";
const DEFINER: &str = "func helper() {}\n";

#[test]
fn dot_slash_and_plain_forms_share_scope() {
    let files = [("./a/x.go", CALLER), ("a/y.go", DEFINER)];
    assert_eq!(about_helper(&files), none());
}

#[test]
fn plain_and_dot_slash_forms_share_scope_reversed() {
    let files = [("a/x.go", CALLER), ("./a/y.go", DEFINER)];
    assert_eq!(about_helper(&files), none());
}

#[test]
fn dot_slash_root_and_bare_file_share_scope() {
    let files = [("./x.go", CALLER), ("y.go", DEFINER)];
    assert_eq!(about_helper(&files), none());
}

#[test]
fn definer_first_with_mixed_forms_shares_scope() {
    let files = [("y.go", DEFINER), ("./x.go", CALLER)];
    assert_eq!(about_helper(&files), none());
}

#[test]
fn backslash_same_dir_shares_scope() {
    let files = [("a\\x.go", CALLER), ("a\\y.go", DEFINER)];
    assert_eq!(about_helper(&files), none());
}

#[test]
fn backslash_different_dirs_do_not_share_scope() {
    let files = [("a\\x.go", CALLER), ("b\\y.go", DEFINER)];
    assert_eq!(about_helper(&files), unresolved());
}

#[test]
fn backslash_same_named_subdirs_under_different_parents_do_not_share() {
    let files = [("a\\src\\x.go", CALLER), ("b\\src\\y.go", DEFINER)];
    assert_eq!(about_helper(&files), unresolved());
}

// guards: forward-slash forms must keep their current behavior
#[test]
fn guard_forward_slash_different_dirs_do_not_share_scope() {
    let files = [("a/x.go", CALLER), ("b/y.go", DEFINER)];
    assert_eq!(about_helper(&files), unresolved());
}

#[test]
fn guard_forward_slash_same_named_subdirs_do_not_share() {
    let files = [("a/src/x.go", CALLER), ("b/src/y.go", DEFINER)];
    assert_eq!(about_helper(&files), unresolved());
}

#[test]
fn guard_dot_slash_different_dirs_do_not_share_scope() {
    let files = [("./a/x.go", CALLER), ("b/y.go", DEFINER)];
    assert_eq!(about_helper(&files), unresolved());
}
