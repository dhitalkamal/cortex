// round 3: an import is a use of the definition it brings in, an exported
// top-level def with no uses says why, and go build-tag twins share uses.
use cortex_core::index::Index;
use cortex_core::{Engine, Symbol};

fn load(files: &[(&str, &str)]) -> Engine {
    let mut e = Engine::new();
    e.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    e
}

fn def(e: &Engine, file: &str, name: &str) -> Symbol {
    let id = e.id_of(file).unwrap();
    e.graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == name)
        .unwrap()
}

#[test]
fn import_counts_once_next_to_calls() {
    let helpers = "def url_for():\n    pass\n\ndef lonely():\n    pass\n";
    let init = "from .helpers import url_for as url_for\n";
    let user = "from .helpers import url_for\n\ndef f():\n    url_for()\n    url_for()\n";
    let e = load(&[
        ("pkg/helpers.py", helpers),
        ("pkg/__init__.py", init),
        ("pkg/user.py", user),
    ]);
    let url_for = def(&e, "pkg/helpers.py", "url_for");
    // code uses stay exact; the total adds one per importing line
    assert_eq!(e.graph().use_count(&url_for), 2);
    assert_eq!(e.graph().total_uses(&url_for), 4);
    assert_eq!(def_total(&e, &url_for), 4);
    let lonely = def(&e, "pkg/helpers.py", "lonely");
    assert_eq!(e.graph().total_uses(&lonely), 0);
}

fn def_total(e: &Engine, d: &Symbol) -> usize {
    let index = Index::new(e.graph());
    let res = index.resolve_all();
    res.use_count(d)
        + index
            .import_counts()
            .get(&(d.file, d.start_byte))
            .copied()
            .unwrap_or(0)
}

#[test]
fn rust_use_counts_as_a_use() {
    let lib = "pub fn helper() {}\n";
    let main = "use crate::lib::helper;\n";
    let e = load(&[("src/lib.rs", lib), ("src/main.rs", main)]);
    let d = def(&e, "src/lib.rs", "helper");
    assert_eq!(e.graph().total_uses(&d), 1);
}

#[test]
fn exported_toplevel_without_uses_is_noted_in_whole_program_mode() {
    let src = "def api():\n    pass\n\ndef _private():\n    pass\n\nclass A:\n    def m(self):\n        pass\n";
    let e = load(&[("m.py", src)]);
    assert_eq!(
        e.graph().reach_note(&def(&e, "m.py", "api")),
        Some("exported")
    );
    assert_eq!(e.graph().reach_note(&def(&e, "m.py", "_private")), None);
    assert_eq!(
        e.graph().reach_note(&def(&e, "m.py", "m")),
        Some("exported")
    ); // public method of a public class
       // an open file is not a closed world
    let mut open = Engine::new();
    open.open("m.py", src);
    let d = open
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "api")
        .unwrap();
    assert_eq!(open.graph().reach_note(&d), None);
}

#[test]
fn go_build_tag_twins_share_uses() {
    let a = "//go:build !tag\n\npackage p\n\ntype T interface{}\n\nvar X T\n";
    let b = "//go:build tag\n\npackage p\n\ntype T interface{}\n";
    let e = load(&[("p/a.go", a), ("p/b.go", b)]);
    assert_eq!(e.graph().use_count(&def(&e, "p/a.go", "T")), 1);
    assert_eq!(e.graph().use_count(&def(&e, "p/b.go", "T")), 1);
}
