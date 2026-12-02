// a python import of a name that the target module only re-exports (it imports
// it from elsewhere, or a package __init__ imports it) is followed through the
// chain to the real def. a chain that ends outside the project links to no
// project def.
#[path = "common/graph.rs"]
mod graph;
#[path = "common/proj.rs"]
mod proj;

use graph::open_all;
use proj::Proj;

type Hit = (String, usize);

fn hit(path: &str, line: usize) -> Hit {
    (path.to_string(), line)
}

#[test]
fn a_flask_style_db_reexport_resolves_to_the_extension_not_a_test_fixture() {
    let files = [
        ("conduit/__init__.py", ""),
        (
            "conduit/extensions.py",
            "from flask_sqlalchemy import SQLAlchemy\n\ndb = SQLAlchemy()\n",
        ),
        ("conduit/database.py", "from .extensions import db\n"),
        ("conduit/articles/__init__.py", ""),
        (
            "conduit/articles/models.py",
            "from conduit.database import (Model, db)\n\nx = db.Table('t')\n",
        ),
        ("tests/conftest.py", "def db(app):\n    return 1\n"),
    ];
    let p = Proj::new(&files);
    assert_eq!(
        p.goto("conduit/articles/models.py", "x = |db.Table"),
        vec![hit("conduit/extensions.py", 3)]
    );

    let agent = open_all(&files);
    let id = agent.id_of("conduit/extensions.py").unwrap();
    // a module-level binding is not a definition, so locate() cannot find it
    let byte = agent.source(id).find("\ndb = ").unwrap() + 1;
    let from_models: Vec<Hit> = agent
        .find_usages(id, byte)
        .into_iter()
        .filter(|l| l.path == "conduit/articles/models.py")
        .map(|l| (l.path, l.line))
        .collect();
    // the import line is listed as a usage too, so check the use is among them
    assert!(from_models.contains(&hit("conduit/articles/models.py", 3)));

    let cid = agent.id_of("tests/conftest.py").unwrap();
    let cbyte = agent.locate(cid, "db").unwrap();
    let conftest_users: Vec<Hit> = agent
        .find_usages(cid, cbyte)
        .into_iter()
        .filter(|l| l.path == "conduit/articles/models.py")
        .map(|l| (l.path, l.line))
        .collect();
    assert_eq!(conftest_users, vec![]);
}

#[test]
fn a_package_init_reexport_resolves_to_the_real_def() {
    let p = Proj::new(&[
        ("pkg/__init__.py", "from .impl import thing\n"),
        ("pkg/impl.py", "def thing():\n    return 1\n"),
        ("app.py", "from pkg import thing\n\nthing()\n"),
        ("other/thing.py", "def thing():\n    return 2\n"),
    ]);
    assert_eq!(p.goto("app.py", "|thing()"), vec![hit("pkg/impl.py", 1)]);
}

#[test]
fn a_two_hop_reexport_chain_resolves_to_the_last_module() {
    let p = Proj::new(&[
        ("a.py", "from b import f\n"),
        ("b.py", "from c import f\n"),
        ("c.py", "def f():\n    return 1\n"),
        ("main.py", "from a import f\n\nf()\n"),
    ]);
    assert_eq!(p.goto("main.py", "|f()"), vec![hit("c.py", 1)]);
}

#[test]
fn a_reexport_of_a_third_party_name_links_to_no_project_def() {
    let p = Proj::new(&[
        ("pkg/__init__.py", "from flask import request\n"),
        ("app.py", "from pkg import request\n\nrequest.args\n"),
        ("other.py", "def request():\n    return 1\n"),
    ]);
    assert_eq!(p.goto("app.py", "|request.args"), vec![hit("app.py", 1)]);
}

#[test]
fn an_import_cycle_terminates_without_a_project_def() {
    let p = Proj::new(&[
        ("a.py", "from b import x\n"),
        ("b.py", "from a import x\n"),
        ("main.py", "from a import x\n\nx\n"),
    ]);
    assert_eq!(p.goto("main.py", "\n|x\n"), vec![hit("main.py", 1)]);
}

#[test]
fn a_namespace_package_from_import_still_resolves_to_its_module() {
    let p = Proj::new(&[
        ("pkg/mod.py", "def func():\n    return 1\n"),
        (
            "app.py",
            "import pkg.mod\nfrom pkg.mod import func\n\npkg.mod.func()\nfunc()\n",
        ),
    ]);
    assert_eq!(p.goto("app.py", "\n|func()\n"), vec![hit("pkg/mod.py", 1)]);
}
