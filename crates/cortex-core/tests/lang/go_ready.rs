// go false positives seen on real projects: import names that differ from
// the last path segment, type aliases, type parameters, and functions used
// only as values.
use cortex_core::Engine;

fn diags(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
    );
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn mentions(msgs: &[String], name: &str) -> Vec<String> {
    msgs.iter()
        .filter(|m| m.contains(&format!("`{name}`")))
        .cloned()
        .collect()
}

#[test]
fn import_names_strip_version_and_go_affixes() {
    let cases = [
        ("gopkg.in/yaml.v3", "yaml"),
        ("github.com/go-playground/validator/v10", "validator"),
        ("github.com/mattn/go-isatty", "isatty"),
        ("github.com/pelletier/go-toml/v2", "toml"),
        ("github.com/goccy/go-json", "json"),
        ("github.com/acme/thing-go", "thing"),
    ];
    for (path, name) in cases {
        let src = format!("package p\nimport \"{path}\"\nfunc f() {{ {name}.Run() }}\n");
        let msgs = diags(&[("x.go", &src)]);
        let msgs: Vec<_> = msgs.iter().filter(|m| !m.contains("`f`")).collect();
        assert!(msgs.is_empty(), "{path}: {msgs:?}");
    }
}

#[test]
fn type_alias_resolves() {
    let a = "package p\ntype Completion = string\ntype Fn = func(a string) []Completion\n";
    let b = "package p\nfunc f(c Completion, g Fn) {}\nvar _ Fn = nil\n";
    let msgs = diags(&[("a.go", a), ("b.go", b)]);
    assert!(mentions(&msgs, "Completion").is_empty(), "{msgs:?}");
    assert!(mentions(&msgs, "Fn").is_empty(), "{msgs:?}");
}

#[test]
fn type_params_resolve() {
    let src = "package p\n\
func get[T any](v any) (res T) { res, _ = v.(T); return }\n\
type Set[K comparable] struct{ m map[K]bool }\n\
func (s *Set[K]) Add(k K) { s.m[k] = true }\n";
    let msgs = diags(&[("x.go", src)]);
    assert!(mentions(&msgs, "T").is_empty(), "{msgs:?}");
    assert!(mentions(&msgs, "K").is_empty(), "{msgs:?}");
}

#[test]
fn function_passed_as_value_is_used() {
    let src = "package p\n\
func handler() {}\n\
func hook() {}\n\
func other() {}\n\
var fn = hook\n\
func f(r Router) { r.GET(\"/\", handler); x := []func(){other}; _ = x }\n";
    let msgs = diags(&[("x.go", src)]);
    for n in ["handler", "hook", "other"] {
        assert!(mentions(&msgs, n).is_empty(), "{n}: {msgs:?}");
    }
}
