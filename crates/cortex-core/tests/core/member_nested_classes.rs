// `self.Custom()` reaches a class nested in a class body, not only methods.
use cortex_core::Engine;

fn load(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn python_nested_class_used_through_self() {
    let src = "\
class Suite:
    class Custom(Exception):
        pass
    class Dead(Exception):
        pass

    def run(self):
        raise self.Custom()
";
    let msgs = load("m.py", src);
    assert!(!msgs.iter().any(|m| m.contains("`Custom`")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("`Dead`")), "{msgs:?}");
}

#[test]
fn python_toplevel_private_class_is_still_checked() {
    let src = "class _Dead:\n    pass\n";
    assert_eq!(load("m.py", src), vec!["unused class `_Dead`".to_string()]);
}
