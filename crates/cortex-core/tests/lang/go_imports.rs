// go imports: an import binds its package name (the last path segment, or
// the alias) so qualifier uses like strings.Split are not unresolved. blank
// and dot imports bind nothing. the type after a package qualifier
// (http.Client, testing.T) belongs to the package and is never reported as
// an unresolved bare type. predeclared identifiers are not handled yet, so
// every assertion filters to messages that mention the names under test.
use cortex_core::Engine;

// open a go file and return the diagnostic messages that mention any of
// the given names (as a backtick-quoted name)
fn about(src: &str, names: &[&str]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("x.go", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .filter(|m| names.iter().any(|n| m.contains(&format!("`{n}`"))))
        .collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn single_import_binds_package_name() {
    let src = "import \"strings\"\n\
func f(x T) { strings.Split(x) }\n";
    assert_eq!(about(src, &["strings"]), none());
}

#[test]
fn grouped_imports_bind_each_package() {
    let src = "import (\n\
\t\"os\"\n\
\t\"path/filepath\"\n\
)\n\
func f() {\n\
\tfilepath.Join()\n\
\tos.Exit()\n\
}\n";
    assert_eq!(about(src, &["os", "filepath", "path"]), none());
}

#[test]
fn selector_operand_form_resolves() {
    let src = "import \"strings\"\n\
func f() { x := strings.Builder{}; x.Reset() }\n";
    assert_eq!(about(src, &["strings"]), none());
}

#[test]
fn nested_path_binds_last_segment() {
    let src = "import \"github.com/acme/pkg/util\"\n\
func f() { util.Run() }\n";
    assert_eq!(about(src, &["util", "acme", "pkg"]), none());
}

#[test]
fn alias_binds_alias_name() {
    let src = "import str \"strings\"\n\
func f(x T) { str.Split(x) }\n";
    assert_eq!(about(src, &["str"]), none());
}

#[test]
fn alias_does_not_bind_original_name() {
    let src = "import str \"strings\"\n\
func f(x T) { strings.Split(x) }\n";
    let got = about(src, &["strings"]);
    assert!(
        got.iter().any(|m| m.contains("unresolved reference")),
        "strings should stay unresolved when only aliased: {got:?}"
    );
}

#[test]
fn unimported_package_is_still_unresolved() {
    let src = "func f(x T) { strings.Split(x) }\n";
    let got = about(src, &["strings"]);
    assert!(
        got.iter().any(|m| m.contains("unresolved reference")),
        "strings without an import should be unresolved: {got:?}"
    );
}

#[test]
fn blank_import_binds_nothing_and_is_quiet() {
    let src = "import _ \"embed\"\n\
func f() {}\n";
    assert_eq!(about(src, &["embed", "_"]), none());
}

#[test]
fn blank_import_does_not_bind_package_name() {
    let src = "import _ \"embed\"\n\
func f() { embed.Run() }\n";
    let got = about(src, &["embed"]);
    assert!(
        got.iter().any(|m| m.contains("unresolved reference")),
        "embed must not resolve through a blank import: {got:?}"
    );
}

#[test]
fn dot_import_binds_nothing_and_is_quiet() {
    let src = "import . \"strings\"\n\
func f() {}\n";
    assert_eq!(about(src, &["strings", "."]), none());
}

#[test]
fn dot_import_does_not_bind_package_name() {
    let src = "import . \"strings\"\n\
func f() { strings.Run() }\n";
    let got = about(src, &["strings"]);
    assert!(
        got.iter().any(|m| m.contains("unresolved reference")),
        "strings must not resolve through a dot import: {got:?}"
    );
}

#[test]
fn qualified_test_type_is_not_a_bare_type() {
    let src = "import \"testing\"\n\
func TestX(t *testing.T) { t.Run() }\n";
    assert_eq!(about(src, &["T", "t", "testing"]), none());
}

#[test]
fn qualified_var_type_is_not_a_bare_type() {
    let src = "import \"net/http\"\n\
var c *http.Client\n";
    assert_eq!(about(src, &["Client", "http", "net"]), none());
}

#[test]
fn qualified_param_type_is_not_a_bare_type() {
    let src = "import \"net/http\"\n\
func f(w http.ResponseWriter) { w.Write() }\n";
    assert_eq!(about(src, &["ResponseWriter", "http", "w"]), none());
}

#[test]
fn qualified_type_never_reported_without_import() {
    let src = "var c *http.Client\n\
func f(w http.ResponseWriter) { w.Write() }\n";
    // the qualifier may be reported, the type after it never
    assert_eq!(about(src, &["Client", "ResponseWriter"]), none());
}

#[test]
fn bare_undefined_type_is_still_reported() {
    let src = "var c *Foo\n";
    let got = about(src, &["Foo"]);
    assert!(
        got.iter().any(|m| m.contains("unresolved type")),
        "bare Foo should be an unresolved type: {got:?}"
    );
}
