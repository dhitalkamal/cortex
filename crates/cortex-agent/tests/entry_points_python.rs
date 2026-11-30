// entry points in python: __main__ guards, pyproject scripts, manage.py,
// django urls, flask and fastapi routes, and test files.
#[path = "common/entry.rs"]
mod entry;

use entry::{row, EpProj};

#[test]
fn main_guard_is_an_entry_point_at_the_if_line() {
    let p = EpProj::new(&[(
        "app.py",
        "import sys\n\ndef run():\n    pass\n\nif __name__ == \"__main__\":\n    run()\n",
    )]);
    assert_eq!(p.rows(), vec![row("app.py", 6, "main", "__main__")]);
}

#[test]
fn pyproject_scripts_point_at_the_target_function() {
    let p = EpProj::new(&[
        (
            "pyproject.toml",
            "[project]\nname = \"pkg\"\n\n[project.scripts]\nmytool = \"pkg.cli:run\"\nbroken = \"pkg.cli:missing\"\n",
        ),
        ("pkg/__init__.py", ""),
        (
            "pkg/cli.py",
            "def helper():\n    pass\n\ndef run():\n    pass\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("pkg/cli.py", 1, "script", "broken"),
            row("pkg/cli.py", 4, "script", "mytool"),
        ]
    );
    assert!(p.reason_of("script", "mytool").contains("pyproject"));
}

#[test]
fn manage_py_is_a_framework_entry() {
    let p = EpProj::new(&[("manage.py", "import os\n\nVALUE = os.name\n")]);
    assert_eq!(p.rows(), vec![row("manage.py", 1, "framework", "manage")]);
}

#[test]
fn django_urlpatterns_mark_referenced_views_as_routes() {
    let p = EpProj::new(&[
        (
            "shop/urls.py",
            "from django.urls import path\nfrom . import views\n\nurlpatterns = [\n    path(\"a/\", views.index),\n]\n",
        ),
        (
            "shop/views.py",
            "def index(request):\n    pass\n\ndef unused(request):\n    pass\n",
        ),
    ]);
    assert_eq!(p.rows(), vec![row("shop/views.py", 1, "route", "index")]);
    assert!(p.reason_of("route", "index").contains("urlpatterns"));
}

#[test]
fn flask_and_fastapi_decorated_functions_are_routes() {
    let p = EpProj::new(&[
        (
            "web.py",
            "from flask import Flask\napp = Flask(__name__)\n\n@app.route(\"/\")\ndef home():\n    pass\n\n@app.get(\"/x\")\ndef x():\n    pass\n\ndef plain():\n    pass\n",
        ),
        (
            "api.py",
            "from fastapi import APIRouter\nrouter = APIRouter()\n\n@router.post(\"/items\")\nasync def make_item():\n    pass\n",
        ),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("api.py", 5, "route", "make_item"),
            row("web.py", 5, "route", "home"),
            row("web.py", 9, "route", "x"),
        ]
    );
}

#[test]
fn test_files_mark_their_test_functions() {
    let p = EpProj::new(&[
        (
            "tests/test_calc.py",
            "def test_add():\n    pass\n\ndef helper():\n    pass\n\ndef test_sub():\n    pass\n",
        ),
        ("calc_test.py", "def test_mul():\n    pass\n"),
        ("calc.py", "def test_not_in_a_test_file():\n    pass\n"),
    ]);
    assert_eq!(
        p.rows(),
        vec![
            row("calc_test.py", 1, "test", "test_mul"),
            row("tests/test_calc.py", 1, "test", "test_add"),
            row("tests/test_calc.py", 7, "test", "test_sub"),
        ]
    );
}
