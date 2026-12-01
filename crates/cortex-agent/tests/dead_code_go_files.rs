// go files in one package never import each other, so an unimported go
// file is not a dead file. def level findings stay as they are.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn go_files_are_never_reported_as_dead_files() {
    let p = DeadProj::new(&[
        ("go.mod", "module example.com/m\n\ngo 1.22\n"),
        (
            "doc.go",
            "// Package main is documented here.\npackage main\n",
        ),
        ("pkg/a.go", "package pkg\n\nfunc Used() {}\n"),
        (
            "pkg/b.go",
            "package pkg\n\nconst Version = \"1\"\n\nfunc unusedHelper() {}\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "pkg/b.go",
            5,
            "def",
            "unusedHelper",
            "exact",
            "pkg/b.go:5"
        )]
    );
}
