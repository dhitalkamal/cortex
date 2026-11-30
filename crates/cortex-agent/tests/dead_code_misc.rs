// dead code across the api: stable order, the root filter, and no effect on
// diagnostics.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

fn mixed() -> DeadProj {
    DeadProj::new(&[
        ("app.py", "if __name__ == \"__main__\":\n    pass\n"),
        ("b/two.py", "def two():\n    pass\n"),
        (
            "a/one.py",
            "def late():\n    pass\n\ndef early():\n    pass\n",
        ),
    ])
}

#[test]
fn findings_are_sorted_by_path_line_kind_name_and_repeatable() {
    let p = mixed();
    let first = p.rows();
    assert_eq!(
        first,
        vec![
            dead("a/one.py", 1, "def", "late", "exact", "a/one.py:1"),
            dead("a/one.py", 1, "file", "one.py", "exact", "a/one.py:1"),
            dead("a/one.py", 4, "def", "early", "exact", "a/one.py:4"),
            dead("b/two.py", 1, "def", "two", "exact", "b/two.py:1"),
            dead("b/two.py", 1, "file", "two.py", "exact", "b/two.py:1"),
        ]
    );
    assert_eq!(p.rows(), first);
}

#[test]
fn root_filter_keeps_only_findings_under_it() {
    let p = mixed();
    assert_eq!(
        p.rows_under(Some("b")),
        vec![
            dead("b/two.py", 1, "def", "two", "exact", "b/two.py:1"),
            dead("b/two.py", 1, "file", "two.py", "exact", "b/two.py:1"),
        ]
    );
}

#[test]
fn dead_code_does_not_change_diagnostics() {
    let p = DeadProj::new(&[
        (
            "app.py",
            "def used():\n    missing_name()\n\nif __name__ == \"__main__\":\n    used()\n",
        ),
        ("orphan.py", "def stray():\n    pass\n"),
    ]);
    let before = format!("{:?}", p.agent.diagnostics());
    let found = p.rows();
    let after = format!("{:?}", p.agent.diagnostics());
    assert_eq!(before, after);
    assert_eq!(found.len(), 2);
}
