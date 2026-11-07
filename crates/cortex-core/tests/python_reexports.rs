// dunder metadata names (`__version__`, `__author__`) are read by tools, so an
// import of one is never unused. other unused imports, in __init__.py or not,
// are still reported.
use cortex_core::Engine;

fn load(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

const META: (&str, &str) = (
    "pkg/meta.py",
    "__title__ = 't'\n__author__ = 'a'\n\nclass Foo:\n    pass\n",
);

#[test]
fn dunder_names_imported_in_init_are_reexports() {
    let init = (
        "pkg/__init__.py",
        "from .meta import (\n    __author__,\n    __title__,\n)\n",
    );
    assert_eq!(load(&[META, init]), Vec::<String>::new());
}

#[test]
fn plain_unused_import_in_init_is_still_reported() {
    let init = ("pkg/__init__.py", "from .meta import Foo\n");
    assert_eq!(load(&[META, init]), vec!["unused import `Foo`".to_string()]);
}

#[test]
fn dunder_import_in_a_normal_module_is_not_reported() {
    let user = (
        "pkg/user.py",
        "from .meta import __author__\n\ndef f():\n    return 1\n",
    );
    assert_eq!(load(&[META, user]), Vec::<String>::new());
}

#[test]
fn unused_import_in_a_normal_module_is_still_reported() {
    let user = (
        "pkg/user.py",
        "from .meta import Foo\n\ndef f():\n    return 1\n",
    );
    assert_eq!(load(&[META, user]), vec!["unused import `Foo`".to_string()]);
}
