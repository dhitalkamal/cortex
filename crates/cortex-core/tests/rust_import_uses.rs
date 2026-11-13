// who counts as using a rust import: a child module reaching it through
// `use super::*`, a block-scoped `use` winning over a module-level fn, and
// the rustc convention that `_name` is intentionally unused.
use cortex_core::Engine;

fn messages(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn import_used_only_by_a_child_through_super_glob_is_used() {
    let msgs = messages(&[
        (
            "src/lib.rs",
            "pub mod tests;\nuse std::mem::swap;\npub fn id() {}\n",
        ),
        (
            "src/tests.rs",
            "use super::*;\npub fn check(a: &mut u8, b: &mut u8) { swap(a, b); id(); }\n",
        ),
    ]);
    assert!(
        !msgs.iter().any(|m| m.contains("unused import")),
        "{msgs:?}"
    );
}

#[test]
fn block_scoped_use_wins_over_a_same_named_module_fn() {
    let msgs = messages(&[(
        "src/lib.rs",
        "pub fn symlink(a: u8) -> u8 {\n    use std::os::unix::fs::symlink;\n    symlink(a)\n}\n",
    )]);
    assert!(
        !msgs.iter().any(|m| m.contains("unused import")),
        "{msgs:?}"
    );
}

#[test]
fn underscore_prefixed_fn_is_intentionally_unused() {
    let msgs = messages(&[("src/main.rs", "fn _compile_check() {}\nfn main() {}\n")]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn type_inside_macro_rules_body_defines_nothing() {
    let msgs = messages(&[(
        "src/lib.rs",
        "use a::Response;\nmacro_rules! imp { () => { impl X for Y { type Response = Response; } }; }\npub fn f(_r: Response) {}\n",
    )]);
    assert!(!msgs.iter().any(|m| m.contains("shadowed")), "{msgs:?}");
}

#[test]
fn common_method_traits_are_never_unused() {
    // `Service` is named by an impl in a.rs, but b.rs only calls its methods
    let msgs = messages(&[
        ("src/main.rs", "mod a;\nmod b;\nfn main() { b::g(); }\n"),
        ("src/a.rs", "use tower::Service;\npub struct S;\nimpl Service<u8> for S {}\n"),
        (
            "src/b.rs",
            "use tower::Service;\nuse std::future::{Future, IntoFuture};\nuse std::error::Error;\npub fn g() {}\n",
        ),
    ]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn primitive_module_import_counts_as_used_by_its_path() {
    let msgs = messages(&[(
        "src/main.rs",
        "use std::{fmt, str};\nfn main() { let _ = str::from_utf8(b\"a\"); let _ = fmt::format(format_args!(\"x\")); }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}

#[test]
fn child_importing_the_parents_import_marks_it_used() {
    let msgs = messages(&[
        ("src/lib.rs", "mod client;\nuse std::mem::swap;\npub fn id() { client::go(); }\n"),
        ("src/client.rs", "use super::swap;\npub fn go() { let (mut a, mut b) = (1, 2); swap(&mut a, &mut b); }\n"),
    ]);
    assert!(
        !msgs.iter().any(|m| m.contains("unused import")),
        "{msgs:?}"
    );
}

#[test]
fn import_used_as_the_head_of_another_use_path_is_used() {
    let msgs = messages(&[(
        "src/main.rs",
        "fn main() {}\n#[cfg(test)]\nmod tests {\n    use axum::{body::Body, http};\n    use http::{Request, StatusCode};\n    fn f(_b: Option<Body>, _r: Request<u8>) -> Option<StatusCode> { None }\n}\n",
    )]);
    assert!(
        !msgs.iter().any(|m| m.contains("unused import `http`")),
        "{msgs:?}"
    );
}

#[test]
fn union_is_a_definition() {
    let msgs = messages(&[(
        "src/main.rs",
        "union U { a: u8, b: i8 }\nfn main() { let _u = U { a: 1 }; }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
