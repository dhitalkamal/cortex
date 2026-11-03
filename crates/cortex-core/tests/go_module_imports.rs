// go module imports: a go.mod's `module` line plus its directory map an
// import path like `example.com/m/internal/a` onto the loaded package in
// that directory. a nested go.mod owns its own subtree. stdlib and
// external paths map to no project package.
use cortex_core::index::Index;
use cortex_core::Engine;

fn load(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine
}

// (module path carried by the import symbol, whether it targets a loaded
// package) for the import binding `name` in `file`
fn import_of(engine: &Engine, file: &str, name: &str) -> Vec<(Option<String>, bool)> {
    let graph = engine.graph();
    let index = Index::new(graph);
    let id = engine.id_of(file);
    graph
        .imports_named(name)
        .into_iter()
        .filter(|s| Some(s.file) == id)
        .map(|s| (s.module.clone(), index.import_targets_project(&s)))
        .collect()
}

const A: &str = "package a\n\nfunc Hello() {}\n";
const GEN: &str = "package gen\n\nfunc Run() {}\n";

fn some(path: &str, targets: bool) -> Vec<(Option<String>, bool)> {
    vec![(Some(path.to_string()), targets)]
}

#[test]
fn project_import_targets_the_loaded_package() {
    let engine = load(&[
        ("go.mod", "module example.com/m\n\ngo 1.22\n"),
        ("internal/a/a.go", A),
        (
            "internal/b/b.go",
            "package b\n\nimport \"example.com/m/internal/a\"\n\nfunc f() { a.Hello() }\n",
        ),
    ]);
    assert_eq!(
        import_of(&engine, "internal/b/b.go", "a"),
        some("example.com/m/internal/a", true)
    );
}

#[test]
fn stdlib_and_external_imports_target_no_project_package() {
    let engine = load(&[
        ("go.mod", "module example.com/m\n"),
        ("internal/a/a.go", A),
        (
            "main.go",
            "package main\n\nimport (\n\t\"fmt\"\n\t\"net/http\"\n\t\"github.com/other/lib\"\n)\n\nfunc main() { fmt.Println(http.StatusOK, lib.X) }\n",
        ),
    ]);
    let got = (
        import_of(&engine, "main.go", "fmt"),
        import_of(&engine, "main.go", "http"),
        import_of(&engine, "main.go", "lib"),
    );
    assert_eq!(
        got,
        (
            some("fmt", false),
            some("net/http", false),
            some("github.com/other/lib", false),
        )
    );
}

#[test]
fn nested_go_mod_resolves_relative_to_its_own_directory() {
    let engine = load(&[
        ("go.mod", "module example.com/m\n"),
        ("tools/go.mod", "module example.com/tools\n"),
        ("tools/gen/gen.go", GEN),
        (
            "tools/cmd/main.go",
            "package main\n\nimport \"example.com/tools/gen\"\n\nfunc main() { gen.Run() }\n",
        ),
    ]);
    assert_eq!(
        import_of(&engine, "tools/cmd/main.go", "gen"),
        some("example.com/tools/gen", true)
    );
}

#[test]
fn root_module_prefix_does_not_apply_inside_a_nested_module() {
    // root's gen/ exists, but tools/ is its own module, so the root module
    // path is just an external path from inside it
    let engine = load(&[
        ("go.mod", "module example.com/m\n"),
        ("gen/gen.go", GEN),
        ("tools/go.mod", "module example.com/tools\n"),
        (
            "tools/cmd/main.go",
            "package main\n\nimport \"example.com/m/gen\"\n\nfunc main() { gen.Run() }\n",
        ),
    ]);
    assert_eq!(
        import_of(&engine, "tools/cmd/main.go", "gen"),
        some("example.com/m/gen", false)
    );
}

#[test]
fn root_module_still_applies_outside_the_nested_module() {
    let engine = load(&[
        ("go.mod", "module example.com/m\n"),
        ("gen/gen.go", GEN),
        ("tools/go.mod", "module example.com/tools\n"),
        (
            "main.go",
            "package main\n\nimport \"example.com/m/gen\"\n\nfunc main() { gen.Run() }\n",
        ),
    ]);
    assert_eq!(
        import_of(&engine, "main.go", "gen"),
        some("example.com/m/gen", true)
    );
}
