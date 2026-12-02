// a python import that cannot be followed to a project module (stdlib, third
// party, or a missing relative module) binds the name to the import itself:
// goto stays in the importing file, find_usages of a same-named def elsewhere
// has no usage from it, and the code graph has no edge into that def.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all};

type Hit = (String, usize);

/// goto at the start of `needle` (first occurrence) in `path`.
fn goto(files: &[(&str, &str)], path: &str, needle: &str) -> Vec<Hit> {
    let agent = open_all(files);
    let src = files.iter().find(|f| f.0 == path).unwrap().1;
    let id = agent.id_of(path).unwrap();
    agent
        .goto_definition(id, src.find(needle).unwrap())
        .into_iter()
        .map(|l| (l.path, l.line))
        .collect()
}

/// usages of `name` as defined in `def_file` that sit in `from_file`.
fn usages_from(files: &[(&str, &str)], def_file: &str, name: &str, from_file: &str) -> Vec<Hit> {
    let agent = open_all(files);
    let id = agent.id_of(def_file).unwrap();
    let byte = agent.locate(id, name).unwrap();
    agent
        .find_usages(id, byte)
        .into_iter()
        .filter(|l| l.path == from_file)
        .map(|l| (l.path, l.line))
        .collect()
}

/// graph edges from any node in `from_file` into a node of `def_file`.
fn edges_into(files: &[(&str, &str)], from_file: &str, def_file: &str) -> Vec<(String, String)> {
    let agent = open_all(files);
    let g = build(&agent, None);
    let file_of = |id: &str| id.split('#').next().unwrap().to_string();
    g.edges()
        .into_iter()
        .filter(|e| e.kind != "contains" && file_of(&e.from) == from_file)
        .filter(|e| file_of(&e.to) == def_file)
        .map(|e| (e.from, e.to))
        .collect()
}

#[test]
fn a_stdlib_module_import_stays_bound_to_its_import_line() {
    let files = [
        ("o.py", "def os():\n    return 1\n"),
        ("main.py", "import os\n\nprint(os.getcwd())\n"),
    ];
    assert_eq!(
        goto(&files, "main.py", "os.getcwd"),
        vec![("main.py".to_string(), 1)]
    );
    assert_eq!(usages_from(&files, "o.py", "os", "main.py"), vec![]);
    assert_eq!(edges_into(&files, "main.py", "o.py"), vec![]);
}

#[test]
fn a_dotted_stdlib_from_import_stays_bound_to_its_import_line() {
    let files = [
        ("other.py", "def join(a):\n    return a\n"),
        ("main.py", "from os.path import join\n\nprint(join('a'))\n"),
    ];
    assert_eq!(
        goto(&files, "main.py", "join('a')"),
        vec![("main.py".to_string(), 1)]
    );
    assert_eq!(usages_from(&files, "other.py", "join", "main.py"), vec![]);
    assert_eq!(edges_into(&files, "main.py", "other.py"), vec![]);
}

#[test]
fn a_dotted_stdlib_plain_import_stays_bound_to_its_import_line() {
    let files = [
        ("o.py", "def os():\n    return 1\n"),
        ("main.py", "import os.path\n\nprint(os.path.join('a'))\n"),
    ];
    assert_eq!(
        goto(&files, "main.py", "os.path.join"),
        vec![("main.py".to_string(), 1)]
    );
    assert_eq!(usages_from(&files, "o.py", "os", "main.py"), vec![]);
    assert_eq!(edges_into(&files, "main.py", "o.py"), vec![]);
}

#[test]
fn a_one_segment_stdlib_from_import_stays_bound_to_its_import_line() {
    let files = [
        ("other.py", "def loads(s):\n    return s\n"),
        ("main.py", "from json import loads\n\nprint(loads('1'))\n"),
    ];
    assert_eq!(
        goto(&files, "main.py", "loads('1')"),
        vec![("main.py".to_string(), 1)]
    );
    assert_eq!(usages_from(&files, "other.py", "loads", "main.py"), vec![]);
    assert_eq!(edges_into(&files, "main.py", "other.py"), vec![]);
}

#[test]
fn a_missing_relative_module_never_links_to_a_same_named_sibling_def() {
    let files = [
        ("pkg/__init__.py", ""),
        ("pkg/main.py", "from .missing import tool\n\ntool()\n"),
        ("pkg/other.py", "def tool():\n    return 2\n"),
    ];
    assert_eq!(
        goto(&files, "pkg/main.py", "tool()"),
        vec![("pkg/main.py".to_string(), 1)]
    );
    assert_eq!(
        usages_from(&files, "pkg/other.py", "tool", "pkg/main.py"),
        vec![]
    );
    assert_eq!(edges_into(&files, "pkg/main.py", "pkg/other.py"), vec![]);
}

#[test]
fn a_real_relative_module_still_resolves() {
    let files = [
        ("pkg/__init__.py", ""),
        ("pkg/main.py", "from .real import tool\n\ntool()\n"),
        ("pkg/real.py", "def tool():\n    return 1\n"),
    ];
    assert_eq!(
        goto(&files, "pkg/main.py", "tool()"),
        vec![("pkg/real.py".to_string(), 1)]
    );
}
