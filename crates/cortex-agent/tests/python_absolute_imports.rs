// a python absolute import (`from pkg.lib import helper`) resolves to the file
// whose module path ends with the dotted path, even when the project is loaded
// under an absolute filesystem root, and never to a same-named def elsewhere.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

#[test]
fn an_absolute_import_resolves_to_its_module_not_a_same_named_def() {
    let p = Proj::new(&[
        ("pkg/__init__.py", ""),
        ("pkg/lib.py", "def helper():\n    return 1\n"),
        ("other/__init__.py", ""),
        ("other/util.py", "def helper():\n    return 2\n"),
        ("app.py", "from pkg.lib import helper\n\nprint(helper())\n"),
    ]);
    assert_eq!(
        p.goto("app.py", "print(|helper())"),
        vec![("pkg/lib.py".to_string(), 1)]
    );
    assert_eq!(
        p.goto("app.py", "import |helper"),
        vec![("pkg/lib.py".to_string(), 1)]
    );
}

#[test]
fn an_absolute_import_picks_the_right_package_among_same_named_modules() {
    let p = Proj::new(&[
        ("app/__init__.py", ""),
        ("app/a/__init__.py", ""),
        ("app/b/__init__.py", ""),
        ("app/a/models.py", "class Item:\n    pass\n"),
        ("app/b/models.py", "class Item:\n    pass\n"),
        (
            "app/a/view.py",
            "from app.a.models import Item\n\nx = Item()\n",
        ),
    ]);
    assert_eq!(
        p.goto("app/a/view.py", "x = |Item()"),
        vec![("app/a/models.py".to_string(), 1)]
    );
    assert_eq!(
        p.goto("app/a/view.py", "import |Item"),
        vec![("app/a/models.py".to_string(), 1)]
    );
}
