// an exported method of an exported type with no uses may be called from
// outside the project, so it carries the "exported" note like a free def.
use cortex_core::Engine;

fn note(path: &str, src: &str, name: &str) -> Option<&'static str> {
    let mut e = Engine::new();
    e.load_files(vec![(path.to_string(), src.to_string())]);
    let d = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap();
    e.graph().reach_note(&d)
}

#[test]
fn go_capitalized_method_on_capitalized_type() {
    let src = "package p\ntype Cmd struct{}\nfunc (c *Cmd) Reset() {}\nfunc (c *Cmd) reset() {}\ntype priv struct{}\nfunc (p priv) Reset2() {}\n";
    assert_eq!(note("p/a.go", src, "Reset"), Some("exported"));
    assert_eq!(note("p/a.go", src, "reset"), None);
    // an exported name may satisfy an outside interface whatever the receiver
    assert_eq!(note("p/a.go", src, "Reset2"), Some("exported"));
}

#[test]
fn rust_pub_method_of_pub_type() {
    let src = "pub struct A;\nimpl A { pub fn go(&self) {} fn hidden(&self) {} }\nstruct B;\nimpl B { pub fn go2(&self) {} }\n";
    assert_eq!(note("src/lib.rs", src, "go"), Some("exported"));
    assert_eq!(note("src/lib.rs", src, "hidden"), None);
    assert_eq!(note("src/lib.rs", src, "go2"), None);
}

#[test]
fn ts_public_method_of_exported_class() {
    let src = "export class A { run() {} }\nclass B { run2() {} }\n";
    assert_eq!(note("a.ts", src, "run"), Some("exported"));
    assert_eq!(note("a.ts", src, "run2"), None);
}

#[test]
fn python_public_method_of_public_class() {
    let src = "class A:\n    def run(self):\n        pass\n    def _hide(self):\n        pass\n\nclass _B:\n    def run2(self):\n        pass\n";
    assert_eq!(note("m.py", src, "run"), Some("exported"));
    assert_eq!(note("m.py", src, "_hide"), None);
    assert_eq!(note("m.py", src, "run2"), None);
}

#[test]
fn open_file_mode_has_no_note() {
    let mut e = Engine::new();
    e.open("m.py", "class A:\n    def run(self):\n        pass\n");
    let d = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "run")
        .unwrap();
    assert_eq!(e.graph().reach_note(&d), None);
}
