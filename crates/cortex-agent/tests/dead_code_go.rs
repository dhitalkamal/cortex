// dead code in go: unexported funcs nothing reaches from main, exported
// funcs of library packages, and _test.go files.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn unused_unexported_funcs_are_dead_and_library_exports_are_not() {
    let p = DeadProj::new(&[
        ("go.mod", "module example.com/m\n\ngo 1.22\n"),
        (
            "main.go",
            "package main\n\nimport \"example.com/m/lib\"\n\nfunc main() {\n\thelper()\n\tlib.Used()\n}\n\nfunc helper() {}\n\nfunc unused() {}\n",
        ),
        (
            "main_test.go",
            "package main\n\nimport \"testing\"\n\nfunc TestHelper(t *testing.T) {}\n",
        ),
        (
            "lib/lib.go",
            "package lib\n\nfunc Used() {}\n\nfunc Unused() {}\n\nfunc hidden() {}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead("lib/lib.go", 7, "def", "hidden", "exact", "lib/lib.go:7"),
            dead("main.go", 12, "def", "unused", "exact", "main.go:12"),
        ]
    );
}
