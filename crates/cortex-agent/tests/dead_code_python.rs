// dead code in python: helpers no __main__ script reaches, modules nobody
// imports, decorated fns, tests and package __init__ exports.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn unused_helper_and_unimported_module_are_dead_but_hooks_and_packages_are_not() {
    let p = DeadProj::new(&[
        (
            "app.py",
            "from helpers import used_helper\n\ndef local_used():\n    pass\n\ndef local_unused():\n    pass\n\n@register\ndef hooked():\n    pass\n\nif __name__ == \"__main__\":\n    used_helper()\n    local_used()\n",
        ),
        ("helpers.py", "def used_helper():\n    pass\n"),
        ("orphan.py", "def stray():\n    pass\n"),
        ("pkg/__init__.py", "from .core import api\n"),
        ("pkg/core.py", "def api():\n    pass\n"),
        ("tests/test_core.py", "def test_core():\n    pass\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead("app.py", 6, "def", "local_unused", "exact", "app.py:6"),
            dead("orphan.py", 1, "def", "stray", "exact", "orphan.py:1"),
            dead("orphan.py", 1, "file", "orphan.py", "exact", "orphan.py:1"),
        ]
    );
}

#[test]
fn def_used_only_by_a_dead_def_is_possible() {
    let p = DeadProj::new(&[(
        "app.py",
        "def dead_top():\n    inner()\n\ndef inner():\n    pass\n\ndef live():\n    pass\n\nif __name__ == \"__main__\":\n    live()\n",
    )]);
    assert_eq!(
        p.rows(),
        vec![
            dead("app.py", 1, "def", "dead_top", "exact", "app.py:1"),
            dead("app.py", 4, "def", "inner", "possible", "app.py:2"),
        ]
    );
}
