// entry points are sorted, deterministic, and filtered by root.
#[path = "common/entry.rs"]
mod entry;

use cortex_agent::Agent;
use entry::{row, EpProj};

#[test]
fn empty_project_has_no_entry_points() {
    assert_eq!(Agent::new().entry_points(None), vec![]);
    let p = EpProj::new(&[("lib/x.go", "package lib\n\nfunc helper() {}\n")]);
    assert_eq!(p.rows(), vec![]);
}

#[test]
fn results_are_sorted_by_path_line_kind_name() {
    let p = EpProj::new(&[
        ("z_test.py", "def test_z():\n    pass\n"),
        ("b.py", "if __name__ == \"__main__\":\n    pass\n"),
        (
            "a_test.py",
            "def test_b():\n    pass\n\ndef test_a():\n    pass\n",
        ),
        (
            "cmd/main.go",
            "package main\n\nfunc main() {}\n\nfunc init() {}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("a_test.py", 1, "test", "test_b"),
            row("a_test.py", 4, "test", "test_a"),
            row("b.py", 1, "main", "__main__"),
            row("cmd/main.go", 3, "main", "main"),
            row("cmd/main.go", 5, "framework", "init"),
            row("z_test.py", 1, "test", "test_z"),
        ]
    );
}

#[test]
fn root_keeps_only_files_under_it_and_respects_dir_boundaries() {
    let p = EpProj::new(&[
        ("a/main.go", "package main\n\nfunc main() {}\n"),
        ("ab/main.go", "package main\n\nfunc main() {}\n"),
        ("b/main.go", "package main\n\nfunc main() {}\n"),
    ]);
    assert_eq!(
        p.rows_under(Some("a")),
        vec![row("a/main.go", 3, "main", "main")]
    );
    assert_eq!(p.rows().len(), 3);
    assert_eq!(p.raw(Some("/no/such/root")), vec![]);
}

#[test]
fn repeated_calls_give_identical_output() {
    let p = EpProj::new(&[
        ("a/main.go", "package main\n\nfunc main() {}\n"),
        ("t_test.py", "def test_x():\n    pass\n"),
        (
            "pages/index.tsx",
            "export default function H() { return <i/>; }\n",
        ),
    ]);
    let first = p.raw(None);
    assert_eq!(first.len(), 3);
    assert_eq!(first, p.raw(None));
}
