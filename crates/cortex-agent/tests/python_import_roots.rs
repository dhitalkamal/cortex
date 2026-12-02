// a one-segment python absolute import (`from json import loads`) only matches
// a module at a source root, never a nested one; a multi-segment import
// matches only on whole path segments.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

#[test]
fn a_one_segment_import_never_matches_a_nested_module() {
    let p = Proj::new(&[
        ("app/__init__.py", ""),
        ("app/json.py", "def loads():\n    return 1\n"),
        ("app/main.py", "from json import loads\n\nloads()\n"),
    ]);
    // json is stdlib here: the name stays bound by its import line
    assert_eq!(
        p.goto("app/main.py", "|loads()\n"),
        vec![("app/main.py".to_string(), 1)]
    );
}

#[test]
fn a_one_segment_import_matches_a_module_at_the_project_root() {
    let p = Proj::new(&[
        ("helper.py", "def run():\n    return 1\n"),
        ("main.py", "from helper import run\n\nrun()\n"),
    ]);
    assert_eq!(
        p.goto("main.py", "|run()\n"),
        vec![("helper.py".to_string(), 1)]
    );
}

#[test]
fn a_dotted_import_matches_whole_path_segments_only() {
    let p = Proj::new(&[
        ("src/pkg/__init__.py", ""),
        ("src/pkg/lib.py", "def helper():\n    return 1\n"),
        ("src/pkg/app.py", "from pkg.lib import helper\n\nhelper()\n"),
        ("xpkg/__init__.py", ""),
        ("xpkg/lib.py", "def helper():\n    return 2\n"),
    ]);
    assert_eq!(
        p.goto("src/pkg/app.py", "|helper()\n"),
        vec![("src/pkg/lib.py".to_string(), 1)]
    );
}

#[test]
fn a_one_segment_import_from_inside_a_package_matches_the_source_root_module() {
    let p = Proj::new(&[
        ("src/pkg/__init__.py", ""),
        ("src/pkg/app.py", "from util import tool\n\nprint(tool())\n"),
        ("src/util.py", "def tool():\n    return 1\n"),
        ("other/__init__.py", ""),
        ("other/nested/__init__.py", ""),
        ("other/nested/util.py", "def tool():\n    return 2\n"),
    ]);
    assert_eq!(
        p.goto("src/pkg/app.py", "print(|tool())"),
        vec![("src/util.py".to_string(), 1)]
    );
}

#[test]
fn a_one_segment_import_matches_the_first_non_package_ancestor_dir() {
    let p = Proj::new(&[
        ("tests/conftest.py", "from helpers import make\n\nmake()\n"),
        ("tests/helpers.py", "def make():\n    return 1\n"),
        ("lib/helpers.py", "def make():\n    return 2\n"),
    ]);
    assert_eq!(
        p.goto("tests/conftest.py", "|make()\n"),
        vec![("tests/helpers.py".to_string(), 1)]
    );
}
