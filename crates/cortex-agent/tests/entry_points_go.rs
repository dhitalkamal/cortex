// entry points in go: func main of package main, Test funcs in _test.go
// files, and init funcs. a func main in another package is not one.
#[path = "common/entry.rs"]
mod entry;

use entry::{row, EpProj};

#[test]
fn go_main_init_and_tests_are_entry_points() {
    let p = EpProj::new(&[
        (
            "cmd/app/main.go",
            "package main\n\nfunc init() {}\n\nfunc main() {}\n",
        ),
        (
            "lib/util.go",
            "package util\n\nfunc main() {}\n\nfunc init() {}\n\nfunc TestNotATest(t *testing.T) {}\n",
        ),
        (
            "lib/util_test.go",
            "package util\n\nimport \"testing\"\n\nfunc TestAdd(t *testing.T) {}\n\nfunc helper(t *testing.T) {}\n\nfunc TestSub(t *testing.T) {}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("cmd/app/main.go", 3, "framework", "init"),
            row("cmd/app/main.go", 5, "main", "main"),
            row("lib/util.go", 5, "framework", "init"),
            row("lib/util_test.go", 5, "test", "TestAdd"),
            row("lib/util_test.go", 9, "test", "TestSub"),
        ]
    );
}

#[test]
fn main_in_a_non_main_package_is_not_an_entry_point() {
    let p = EpProj::new(&[("lib/x.go", "package lib\n\nfunc main() {}\n")]);
    assert_eq!(p.rows(), vec![]);
}

#[test]
fn go_init_reason_says_it_runs_on_package_load() {
    let p = EpProj::new(&[("a/a.go", "package a\n\nfunc init() {}\n")]);
    assert!(p.reason_of("framework", "init").contains("package load"));
}
