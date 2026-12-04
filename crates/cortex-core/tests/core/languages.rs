// end-to-end coverage for lazily-registered languages: opening a file in the
// language must resolve an intra-file call and produce highlight spans, proving
// the whole pipeline (parse, tags, resolution, highlight) works through the
// registry with no engine changes. mirrors supports_java_and_c in resolution.rs.
use cortex_core::Engine;

// resolve the single self-call and confirm highlighting, given a source whose
// `helper` is defined once and called once.
fn assert_single_self_call(path: &str, src: &str) {
    let mut engine = Engine::new();
    let f = engine.open(path, src);

    let helper = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == f && d.name == "helper")
        .unwrap_or_else(|| panic!("no `helper` definition found in {path}"));

    assert_eq!(
        engine.graph().usages(&helper).len(),
        1,
        "expected exactly one usage of helper in {path}"
    );
    assert!(
        !engine.highlights(f).is_empty(),
        "expected highlight spans for {path}"
    );
}

#[test]
fn supports_cpp() {
    assert_single_self_call(
        "m.cpp",
        "int helper() { return 0; }\nint run() { return helper(); }\n",
    );
}

#[test]
fn supports_ruby() {
    // ruby: a bare `helper` is lexically identical to a variable read, so the
    // call form `helper()` is what parses as a call node the tags query can see.
    assert_single_self_call("s.rb", "def helper\n  0\nend\ndef run\n  helper()\nend\n");
}

#[test]
fn supports_kotlin() {
    assert_single_self_call(
        "s.kt",
        "fun helper(): Int { return 0 }\nfun run(): Int { return helper() }\n",
    );
}
