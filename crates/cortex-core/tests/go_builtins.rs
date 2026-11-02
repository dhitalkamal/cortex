// go predeclared identifiers: builtin funcs, types and constants resolve
// without a definition, so they raise no unresolved reference or type. they
// are scoped to go only. a local def of the same name wins, and genuinely
// undefined names are still reported.
use cortex_core::Engine;

// open a file and return every graph diagnostic message
fn messages_in(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open(path, src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn messages(src: &str) -> Vec<String> {
    messages_in("x.go", src)
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn builtin_funcs_a_to_m_resolve() {
    let src = "package p\n\nfunc run(x []int, m map[string]int, c chan int) {\n\t_ = len(x)\n\t_ = cap(x)\n\tx = append(x, 1)\n\t_ = make([]int, 2)\n\t_ = new(int)\n\tdelete(m, \"a\")\n\tcopy(x, x)\n\tclose(c)\n\tclear(m)\n\t_ = min(1, 2)\n\t_ = max(1, 2)\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn builtin_funcs_panic_recover_print_resolve() {
    let src = "package p\n\nfunc run(v any) {\n\tdefer func() {\n\t\t_ = recover()\n\t}()\n\tprint(v)\n\tprintln(v)\n\tpanic(v)\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn builtin_types_in_params_and_results_resolve() {
    let src = "package p\n\nfunc f(a int, b string) error {\n\treturn nil\n}\n\nfunc g(a int8, b int16, c int32, d int64) uint {\n\treturn 0\n}\n\nfunc h(a uint8, b uint16, c uint32, d uint64, e uintptr) float32 {\n\treturn 0\n}\n\nfunc i(a float64, b complex64, c complex128, d bool) (byte, rune) {\n\treturn 0, 0\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn builtin_types_in_vars_and_composites_resolve() {
    let src = "package p\n\nvar x float64\n\nvar b []byte\n\nvar m map[string]any\n\nvar p *int\n\ntype key comparable\n\nfunc run() {\n\tvar r rune\n\t_ = r\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn builtin_constants_resolve() {
    let src = "package p\n\nconst (\n\ta = iota\n\tb\n)\n\nfunc ok(e error) bool {\n\tif e == nil {\n\t\treturn true\n\t}\n\treturn false\n}\n\nfunc none() error {\n\treturn nil\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn realistic_function_with_builtins_resolves() {
    let src = "package p\n\nfunc parse(in []byte, limit int) (map[string]any, error) {\n\tout := make(map[string]any)\n\tfor i := 0; i < len(in) && i < limit; i++ {\n\t\tif in[i] == 0 {\n\t\t\tpanic(\"nul\")\n\t\t}\n\t\tout[string(in[i])] = true\n\t}\n\tif len(out) == 0 {\n\t\treturn nil, nil\n\t}\n\treturn out, nil\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn local_def_shadows_builtin_name() {
    let src = "package p\n\nfunc min(a, b int) int {\n\tif a < b {\n\t\treturn a\n\t}\n\treturn b\n}\n\nfunc run() int {\n\treturn min(1, 2)\n}\n";
    assert_eq!(messages(src), none());
}

#[test]
fn undefined_name_and_type_still_reported_next_to_builtins() {
    let src = "package p\n\nfunc run(x []int, f Foo) int {\n\tfrobnicate()\n\treturn len(x)\n}\n";
    let got = messages(src);
    assert!(
        got.iter().any(|m| m.contains("`frobnicate`")),
        "frobnicate not reported: {got:?}"
    );
    assert!(
        got.iter().any(|m| m.contains("`Foo`")),
        "Foo not reported: {got:?}"
    );
    assert!(
        !got.iter()
            .any(|m| m.contains("`len`") || m.contains("`int`")),
        "builtin reported: {got:?}"
    );
}

#[test]
fn go_builtins_do_not_leak_into_python() {
    let src = "def run(x):\n    panic(x)\n    return nil\n";
    let got = messages_in("m.py", src);
    assert!(
        got.iter().any(|m| m.contains("`panic`")),
        "panic not reported in python: {got:?}"
    );
    assert!(
        got.iter().any(|m| m.contains("`nil`")),
        "nil not reported in python: {got:?}"
    );
}

#[test]
fn python_builtins_do_not_leak_into_go() {
    let src = "package p\n\nfunc run(x []int) {\n\tsorted(x)\n}\n";
    let got = messages(src);
    assert!(
        got.iter().any(|m| m.contains("`sorted`")),
        "sorted not reported in go: {got:?}"
    );
}
