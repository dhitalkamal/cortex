// go bindings that were missed: select receive cases, multi-name const/var
// specs, and qualified types (`*exec.Cmd`) counting as import uses.
use cortex_core::Engine;

fn diags(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("x.go", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn about(src: &str, names: &[&str]) -> Vec<String> {
    diags(src)
        .into_iter()
        .filter(|m| names.iter().any(|n| m.contains(&format!("`{n}`"))))
        .collect()
}

#[test]
fn select_receive_binds_in_case_body() {
    let src = "func f(sig chan int) int {\n\
\tselect {\n\
\tcase s := <-sig:\n\
\t\treturn s + 1\n\
\t}\n\
\treturn 0\n}\n";
    assert_eq!(about(src, &["s"]), Vec::<String>::new());
}

#[test]
fn select_receive_with_ok_binds_both() {
    let src = "func f(ch chan int) int {\n\
\tselect {\n\
\tcase v, ok := <-ch:\n\
\t\tif ok {\n\t\t\treturn v\n\t\t}\n\
\t}\n\
\treturn 0\n}\n";
    assert_eq!(about(src, &["v", "ok"]), Vec::<String>::new());
}

#[test]
fn select_receive_assign_uses_outer_variable() {
    let src = "func f(ch chan int) int {\n\
\tvar x int\n\
\tselect {\n\
\tcase x = <-ch:\n\t\treturn x\n\t}\n\
\treturn 0\n}\n";
    assert_eq!(about(src, &["x"]), Vec::<String>::new());
}

#[test]
fn multi_name_const_binds_every_name() {
    let src = "func f() int {\n\tconst a, b = 3, 1\n\treturn 10 - 1 - b + a\n}\n";
    assert_eq!(about(src, &["a", "b"]), Vec::<String>::new());
}

#[test]
fn multi_name_var_binds_every_name() {
    let src = "func f() int {\n\tvar a, b = 3, 1\n\treturn 10 - 1 - b + a\n}\n";
    assert_eq!(about(src, &["a", "b"]), Vec::<String>::new());
}

#[test]
fn pointer_qualified_type_counts_as_import_use() {
    let src = "package p\n\nimport \"os/exec\"\n\nfunc run(c *exec.Cmd) error {\n\treturn nil\n}\n";
    assert_eq!(about(src, &["exec"]), Vec::<String>::new());
}

#[test]
fn import_used_in_pointer_type_survives_same_named_method() {
    let src = "package p\n\nimport \"os/exec\"\n\ntype P struct{}\n\n\
func run(c *exec.Cmd) error {\n\treturn nil\n}\n\n\
func (p *P) exec() {}\n";
    assert_eq!(about(src, &["exec"]), Vec::<String>::new());
}

#[test]
fn import_used_in_embedded_pointer_field() {
    let src = "package p\n\nimport \"os/exec\"\n\ntype T struct{ *exec.Cmd }\n";
    assert_eq!(about(src, &["exec"]), Vec::<String>::new());
}

#[test]
fn unused_import_still_flagged() {
    let src = "package p\n\nimport \"os/exec\"\n\nfunc run() {}\n";
    assert_eq!(about(src, &["exec"]).len(), 1);
}
