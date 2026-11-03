// names an import can be used through besides a call: annotations, base
// classes, except clauses, string annotations, and __all__. an import none of
// these touch is still reported.
use cortex_core::Engine;

fn load(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine.diagnostics().into_iter().map(|d| d.message).collect()
}

const LIB: (&str, &str) = (
    "pkg/lib.py",
    "class Foo:\n    pass\n\nclass Err(Exception):\n    pass\n\nclass Base:\n    pass\n",
);

#[test]
fn unused_project_import_is_reported() {
    let user = ("pkg/user.py", "from .lib import Foo\n\ndef f():\n    return 1\n");
    assert_eq!(
        load(&[LIB, user]),
        vec!["unused import `Foo`".to_string()]
    );
}

#[test]
fn parameter_and_return_annotations_use_the_import() {
    let user = (
        "pkg/user.py",
        "from .lib import Foo\nfrom .lib import Err\n\ndef f(x: Foo, y: list[Err] = None) -> Foo:\n    return x\n",
    );
    assert_eq!(load(&[LIB, user]), Vec::<String>::new());
}

#[test]
fn variable_annotation_and_base_class_use_the_import() {
    let user = (
        "pkg/user.py",
        "from .lib import Foo\nfrom .lib import Base\n\nclass Child(Base):\n    slot: Foo\n",
    );
    assert_eq!(load(&[LIB, user]), Vec::<String>::new());
}

#[test]
fn generic_base_and_except_clause_use_the_import() {
    let user = (
        "pkg/user.py",
        "import typing as t\nfrom .lib import Base\nfrom .lib import Err\n\nclass Child(t.Generic[t.Any], Base):\n    pass\n\ndef run():\n    try:\n        pass\n    except (Err, ValueError):\n        pass\n",
    );
    assert_eq!(load(&[LIB, user]), Vec::<String>::new());
}

#[test]
fn string_annotations_use_the_import() {
    let user = (
        "pkg/user.py",
        "import typing as t\nfrom .lib import Foo\nfrom .lib import Base\n\ndef f(x: \"Foo\") -> t.Optional[\"Base\"]:\n    return None\n",
    );
    assert_eq!(load(&[LIB, user]), Vec::<String>::new());
}

#[test]
fn a_string_outside_an_annotation_is_not_a_use() {
    let user = (
        "pkg/user.py",
        "from .lib import Foo\n\ndef f():\n    return \"Foo\"\n",
    );
    assert_eq!(
        load(&[LIB, user]),
        vec!["unused import `Foo`".to_string()]
    );
}

#[test]
fn dunder_all_entry_uses_the_import() {
    let user = (
        "pkg/user.py",
        "from .lib import Foo\nfrom .lib import Err\n\n__all__ = [\"Foo\"]\n",
    );
    assert_eq!(
        load(&[LIB, user]),
        vec!["unused import `Err`".to_string()]
    );
}

#[test]
fn redundant_alias_is_an_explicit_reexport() {
    let user = (
        "pkg/__init__.py",
        "from .lib import Foo as Foo\nfrom .lib import Err as Other\nfrom . import lib as lib\n",
    );
    assert_eq!(
        load(&[LIB, user]),
        vec!["unused import `Other`".to_string()]
    );
}

#[test]
fn type_checking_import_used_only_in_annotation_is_used() {
    let user = (
        "pkg/user.py",
        "import typing as t\n\nif t.TYPE_CHECKING:\n    from .lib import Foo\n\ndef f(x: Foo):\n    return x\n",
    );
    assert_eq!(load(&[LIB, user]), Vec::<String>::new());
}

#[test]
fn undefined_annotation_name_is_not_a_new_error() {
    let user = (
        "pkg/user.py",
        "def f(x: Mystery) -> Other:\n    return x\n",
    );
    assert_eq!(load(&[LIB, user]), Vec::<String>::new());
}

#[test]
fn string_in_a_typing_subscript_value_uses_the_import() {
    let user = (
        "pkg/user.py",
        "import typing as t\nfrom .lib import Foo\nfrom .lib import Err\n\nHook = t.Callable[[\"Foo\"], t.Any]\nCfg = {\"Err\": 1}\n",
    );
    assert_eq!(
        load(&[LIB, user]),
        vec!["unused import `Err`".to_string()]
    );
}

#[test]
fn noqa_comment_keeps_an_import() {
    let user = (
        "pkg/user.py",
        "from .lib import Foo  # noqa: F401\nfrom .lib import Err  # noqa\nfrom .lib import Base  # noqa: E501\nfrom .lib import (\n    Foo as Foo2,  # noqa: F401\n)\n",
    );
    assert_eq!(
        load(&[LIB, user]),
        vec!["unused import `Base`".to_string()]
    );
}
