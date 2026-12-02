// dead code in python: a def used through a module alias (db.init_app) or
// through an aliased named import (is_prepared as _is_prepared) is used.
#[path = "common/dead.rs"]
mod dead;

use dead::{dead, DeadProj, Row};

const APP: &str =
    "import pkg.service\nfrom pkg.service import run\n\nif __name__ == \"__main__\":\n    run()\n";
const DB: &str = "def init_app(app):\n    return app\n\ndef unused_helper():\n    return 0\n";
const TYPES: &str = "class GetKwargs:\n    pass\n\ndef has_read(x):\n    return x\n\ndef is_prepared(r):\n    return r\n\ndef unused_helper():\n    return 0\n";

fn rows_of(service: &str) -> Vec<Row> {
    let p = DeadProj::new(&[
        ("app.py", APP),
        ("pkg/__init__.py", ""),
        ("pkg/db.py", DB),
        ("pkg/_types.py", TYPES),
        ("pkg/service.py", service),
    ]);
    p.rows()
}

fn d(path: &str, line: usize, name: &str) -> Row {
    dead(path, line, "def", name, "exact", &format!("{path}:{line}"))
}

fn file(path: &str, name: &str) -> Row {
    dead(path, 1, "file", name, "exact", &format!("{path}:1"))
}

// rows come in path order ("_types" sorts before "db"), then line.
fn db_case(service: &str) {
    assert_eq!(
        rows_of(service),
        vec![
            d("pkg/_types.py", 1, "GetKwargs"),
            file("pkg/_types.py", "_types.py"),
            d("pkg/_types.py", 4, "has_read"),
            d("pkg/_types.py", 7, "is_prepared"),
            d("pkg/_types.py", 10, "unused_helper"),
            d("pkg/db.py", 4, "unused_helper"),
        ]
    );
}

#[test]
fn db_alias_via_from_dot_import_uses_init_app() {
    db_case("from . import db\n\ndef run():\n    db.init_app(1)\n");
}

#[test]
fn db_alias_via_from_pkg_import_uses_init_app() {
    db_case("from pkg import db\n\ndef run():\n    db.init_app(1)\n");
}

#[test]
fn db_alias_via_import_as_uses_init_app() {
    db_case("import pkg.db as db\n\ndef run():\n    db.init_app(1)\n");
}

#[test]
fn renamed_module_alias_uses_function_and_annotation_class() {
    assert_eq!(
        rows_of(
            "from . import _types as _t\n\ndef run(x: Unpack[_t.GetKwargs]):\n    return _t.has_read(x)\n",
        ),
        vec![
            d("pkg/_types.py", 7, "is_prepared"),
            d("pkg/_types.py", 10, "unused_helper"),
            d("pkg/db.py", 1, "init_app"),
            file("pkg/db.py", "db.py"),
            d("pkg/db.py", 4, "unused_helper"),
        ]
    );
}

#[test]
fn aliased_named_import_uses_the_def() {
    assert_eq!(
        rows_of(
            "from ._types import is_prepared as _is_prepared\n\ndef run(r):\n    return _is_prepared(r)\n",
        ),
        vec![
            d("pkg/_types.py", 1, "GetKwargs"),
            d("pkg/_types.py", 4, "has_read"),
            d("pkg/_types.py", 10, "unused_helper"),
            d("pkg/db.py", 1, "init_app"),
            file("pkg/db.py", "db.py"),
            d("pkg/db.py", 4, "unused_helper"),
        ]
    );
}

#[test]
fn all_three_forms_together_leave_only_unused_helpers() {
    assert_eq!(
        rows_of(
            "from . import db\nfrom . import _types as _t\nfrom ._types import is_prepared as _is_prepared\n\ndef run(x: _t.GetKwargs):\n    db.init_app(x)\n    _t.has_read(x)\n    return _is_prepared(x)\n",
        ),
        vec![
            d("pkg/_types.py", 10, "unused_helper"),
            d("pkg/db.py", 4, "unused_helper"),
        ]
    );
}

#[test]
fn non_ascii_top_level_import_does_not_panic() {
    let p = DeadProj::new(&[
        (
            "app.py",
            "import é\n\nif __name__ == \"__main__\":\n    é.f()\n",
        ),
        ("é.py", "def f():\n    return 1\n"),
    ]);
    assert_eq!(p.rows(), vec![]);
}
