// dead code in python: PEP 562 module hooks and tool-run config/entry files
// are called by the runtime or a tool, never by an import in the project.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj};

#[test]
fn module_getattr_and_dir_hooks_are_not_dead_but_plain_helper_is() {
    let p = DeadProj::new(&[
        (
            "app.py",
            "from pkg import lazy\n\ndef run():\n    lazy.thing\n\nif __name__ == \"__main__\":\n    run()\n",
        ),
        ("pkg/__init__.py", "\n"),
        (
            "pkg/lazy.py",
            "def __getattr__(name):\n    return name\n\ndef __dir__():\n    return []\n\ndef helper():\n    pass\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![dead(
            "pkg/lazy.py",
            7,
            "def",
            "helper",
            "exact",
            "pkg/lazy.py:7"
        )]
    );
}

#[test]
fn sphinx_conf_and_manage_script_are_not_dead_but_other_stray_files_are() {
    let p = DeadProj::new(&[
        (
            "docs/conf.py",
            "def github_link():\n    return \"x\"\n\ndef setup(app):\n    github_link()\n",
        ),
        (
            "manage.py",
            "def main():\n    pass\n\nif __name__ == \"__main__\":\n    main()\n",
        ),
        ("docs/helpers.py", "def stray():\n    pass\n"),
        ("src/conf.py", "def other():\n    pass\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            dead(
                "docs/helpers.py",
                1,
                "def",
                "stray",
                "exact",
                "docs/helpers.py:1"
            ),
            dead(
                "docs/helpers.py",
                1,
                "file",
                "helpers.py",
                "exact",
                "docs/helpers.py:1"
            ),
            dead("src/conf.py", 1, "def", "other", "exact", "src/conf.py:1"),
            dead(
                "src/conf.py",
                1,
                "file",
                "conf.py",
                "exact",
                "src/conf.py:1"
            ),
        ]
    );
}
