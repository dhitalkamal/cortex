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

#[test]
fn function_nested_in_a_method_is_a_local_not_a_method() {
    let src = "\
class Group:
    def command(self, wrap):
        def decorator(f):
            return f
        return decorator
";
    // `command` itself is unused; `decorator` resolves to its return
    assert_eq!(load(&[("m.py", src)]), vec!["unused method `command`".to_string()]);
}

#[test]
fn class_body_alias_of_a_method_uses_it() {
    let src = "\
class Tag:
    def to_json(self, v):
        return v

    tag = to_json
";
    assert_eq!(load(&[("m.py", src)]), Vec::<String>::new());
}

#[test]
fn import_with_fallback_def_in_the_except_branch_is_not_shadowed() {
    let src = "\
try:
    from fast import impl
except ImportError:
    def impl():
        return 1

def run():
    return impl()
";
    assert_eq!(load(&[("m.py", src)]), Vec::<String>::new());
}

#[test]
fn straight_line_redefinition_of_an_import_is_still_shadowing() {
    let src = "\
from fast import impl

def impl():
    return 1

def run():
    return impl()
";
    assert_eq!(
        load(&[("m.py", src)]),
        vec!["import `impl` is shadowed by a local definition".to_string()]
    );
}

#[test]
fn def_in_a_branch_does_not_shadow_a_toplevel_import_of_the_same_name() {
    let src = "\
import sys
from compat import bypass

if sys.platform == 'win32':
    def bypass(host):
        return True

def run(h):
    return bypass(h)
";
    assert_eq!(load(&[("m.py", src)]), Vec::<String>::new());
}

#[test]
fn import_and_conditional_def_of_one_name_are_both_used_by_a_read() {
    let compat = "def bypass(h):\n    return False\n";
    let user = "\
import sys
from compat import bypass

if sys.platform == 'win32':
    def bypass(host):
        return True

def run(h):
    return bypass(h)
";
    let msgs = load(&[("compat.py", compat), ("user.py", user)]);
    assert!(!msgs.iter().any(|m| m.contains("unused import")), "{msgs:?}");
}

#[test]
fn unconditional_def_still_leaves_the_import_unused() {
    let compat = "def bypass(h):\n    return False\n";
    let user = "\
from compat import bypass

def bypass(host):
    return True

def run(h):
    return bypass(h)
";
    let msgs = load(&[("compat.py", compat), ("user.py", user)]);
    // a straight-line redefinition is reported (as shadowing), not rescued
    assert!(msgs.iter().any(|m| m.contains("import `bypass`")), "{msgs:?}");
}
