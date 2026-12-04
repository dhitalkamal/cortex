// edit reports tell the truth: a refactor that changed nothing lists no
// changed files, so an agent does not re-read or re-save an untouched file.
use cortex_agent::Agent;

#[test]
fn noop_inline_reports_no_changed_files() {
    let mut agent = Agent::new();
    let src = "fn f() -> i32 {\n    let mut x = 1;\n    x = 2;\n    x\n}\n";
    let file = agent.open("t.rs", src);
    // a reassigned variable is never inlined
    let r = agent.inline_variable(file, src.find("let").unwrap());
    assert!(!r.applied);
    assert!(r.changed_files.is_empty(), "{:?}", r.changed_files);
}

#[test]
fn noop_extract_reports_no_changed_files() {
    let mut agent = Agent::new();
    let src = "fn f() -> i32 {\n    1\n}\n";
    let file = agent.open("t.rs", src);
    // an empty range extracts nothing
    let r = agent.extract_function(file, 5, 5, "g");
    assert!(!r.applied);
    assert!(r.changed_files.is_empty(), "{:?}", r.changed_files);
}

#[test]
fn applied_inline_lists_its_file() {
    let mut agent = Agent::new();
    let src = "fn f() -> i32 {\n    let x = 1;\n    x\n}\n";
    let file = agent.open("t.rs", src);
    let r = agent.inline_variable(file, src.find("let").unwrap());
    assert!(r.applied);
    assert_eq!(r.changed_files, vec!["t.rs".to_string()]);
}
