use cortex_core::{Engine, HlKind};

#[test]
fn highlights_keywords_comments_and_strings() {
    let mut engine = Engine::new();
    let f = engine.open(
        "h.rs",
        "// a comment\nfn main() {\n    let s = \"hi\";\n    let n = 42;\n}\n",
    );
    let spans = engine.highlights(f);
    let kinds: Vec<HlKind> = spans.iter().map(|s| s.kind).collect();

    assert!(kinds.contains(&HlKind::Comment));
    assert!(kinds.contains(&HlKind::Keyword)); // fn / let
    assert!(kinds.contains(&HlKind::String)); // "hi"
                                              // Rust tags integer literals as a constant, not a number.
    assert!(kinds.contains(&HlKind::Number) || kinds.contains(&HlKind::Constant));
}

#[test]
fn highlights_work_for_python_and_go() {
    let mut engine = Engine::new();
    let py = engine.open("s.py", "def run():\n    return 1\n");
    let go = engine.open("s.go", "func run() int { return 1 }\n");
    assert!(engine
        .highlights(py)
        .iter()
        .any(|s| s.kind == HlKind::Keyword));
    assert!(engine
        .highlights(go)
        .iter()
        .any(|s| s.kind == HlKind::Keyword));
}
