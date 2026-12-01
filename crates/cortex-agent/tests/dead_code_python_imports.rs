// dead code in python: a module that any import statement reaches is used,
// even when it defines only variables (no def, so no dependency edge).
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn modules_imported_only_for_variables_are_used_but_an_orphan_is_dead() {
    let p = DeadProj::new(&[
        (
            "app.py",
            "import pkg.consts\nfrom pkg.mod import run\n\nif __name__ == \"__main__\":\n    run()\n",
        ),
        ("pkg/__init__.py", ""),
        (
            "pkg/mod.py",
            "from .globals import request\nfrom . import typing as ft\n\ndef run():\n    return request, ft\n",
        ),
        ("pkg/globals.py", "request = Proxy()\n"),
        ("pkg/typing.py", "Alias = int\nOther = str\n"),
        ("pkg/consts.py", "LIMIT = 10\n"),
        ("orphan.py", "ORPHAN = 1\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "orphan.py",
            1,
            "file",
            "orphan.py",
            "exact",
            "orphan.py:1"
        )]
    );
}
