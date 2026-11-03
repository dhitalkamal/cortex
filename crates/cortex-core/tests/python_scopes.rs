// python scoping: only def and class bodies open a scope. a def inside
// `if`/`try`/`with` is a module-level name, a later def of the same name
// rebinds it, and a method is not visible to bare names.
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

#[test]
fn private_def_under_if_is_module_level_and_checked_as_such() {
    let src = "\
import sys

if sys.platform == 'win32':
    def _win():
        pass
    def _win_dead():
        pass

def run():
    return _win
";
    assert_eq!(load(&[("m.py", src)]), vec!["unused function `_win_dead`".to_string()]);
}

#[test]
fn def_under_try_and_if_is_importable_from_another_file() {
    let a = "try:\n    import fast\nexcept ImportError:\n    def _impl():\n        return 1\n";
    let b = "from a import _impl\n\ndef run():\n    return _impl()\n";
    assert_eq!(load(&[("a.py", a), ("b.py", b)]), Vec::<String>::new());
}

#[test]
fn redefined_class_in_one_scope_is_used_by_the_refs_after_each_def() {
    let src = "\
def check(find):
    class Module:
        app = 1
    find(Module)

    class Module:
        application = 2
    find(Module)
";
    assert_eq!(load(&[("m.py", src)]), Vec::<String>::new());
}

#[test]
fn import_rebinding_a_local_name_is_used() {
    let lib = "class Client:\n    pass\n";
    let user = "\
from lib import Client as _unused_marker

def make(cls):
    if cls is None:
        from lib import Client as cls
    return cls()
";
    // the import `cls` is read through the local name `cls`
    let msgs = load(&[("lib.py", lib), ("user.py", user)]);
    assert!(!msgs.iter().any(|m| m.contains("`cls`")), "{msgs:?}");
}

#[test]
fn bare_name_does_not_resolve_to_a_method() {
    let a = "from helpers import dumps\n\nclass Tag:\n    def dumps(self, v):\n        return dumps(v)\n";
    let b = "def dumps(v):\n    return v\n";
    let msgs = load(&[("a.py", a), ("helpers.py", b)]);
    assert!(!msgs.iter().any(|m| m.contains("import `dumps`")), "{msgs:?}");
}
