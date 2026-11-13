// a go method with an exported name may satisfy an interface declared in
// another package, which cortex cannot see; its 0-use note says so.
use cortex_core::Engine;

fn note(files: &[(&str, &str)], name: &str) -> Option<&'static str> {
    let mut e = Engine::new();
    e.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    let d = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap();
    e.graph().reach_note(&d)
}

const SRC: &str = "\
package p

type sorter struct{}

func (s sorter) Swap(i, j int) {}
func (s sorter) Extra() {}
func (s sorter) hidden() {}

type Lesser interface {
	Swap(i, j int)
}
";

#[test]
fn method_named_in_a_project_interface_is_noted_interface() {
    assert_eq!(note(&[("p/a.go", SRC)], "Swap"), Some("interface"));
}

#[test]
fn interface_in_another_file_counts() {
    let a = "package p\ntype s struct{}\nfunc (x s) Swap() {}\n";
    let b = "package p\ntype L interface { Swap() }\n";
    assert_eq!(
        note(&[("p/a.go", a), ("p/b.go", b)], "Swap"),
        Some("interface")
    );
}

#[test]
fn exported_method_of_unexported_type_is_noted_exported() {
    assert_eq!(note(&[("p/a.go", SRC)], "Extra"), Some("exported"));
}

#[test]
fn unexported_method_name_has_no_note() {
    assert_eq!(note(&[("p/a.go", SRC)], "hidden"), None);
}
