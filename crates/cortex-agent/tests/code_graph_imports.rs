// code_graph imports edges: file -> def at the import line for each bound name
// that resolves into another file; a binding-less import (`import "./x"`,
// `import("./x")`) is file -> file. confidence exact.
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all, pos};

const X_TS: &str = "export const a = 1;\nexport function b() {\n  return 2;\n}\n";

#[test]
fn ts_named_import_points_at_the_def_on_the_import_line() {
    let user = "import { a, b } from \"./x\";\nexport const n = a + b();\n";
    let agent = open_all(&[("src/x.ts", X_TS), ("src/user.ts", user)]);
    let g = build(&agent, None);
    let (l, c) = pos(user, "a", 0);
    g.expect(
        "src/user.ts",
        "src/x.ts#a@1",
        "imports",
        "exact",
        ("src/user.ts", l, c),
    );
    let (l, c) = pos(user, "b", 0);
    g.expect(
        "src/user.ts",
        "src/x.ts#b@2",
        "imports",
        "exact",
        ("src/user.ts", l, c),
    );
}

#[test]
fn ts_reexport_is_a_references_edge_from_the_file() {
    // find_usages lists the re-export untagged (not as an import), so the
    // graph records a references edge, not imports
    let barrel = "export { a } from \"./x\";\n";
    let agent = open_all(&[("src/x.ts", X_TS), ("src/index.ts", barrel)]);
    let g = build(&agent, None);
    let (l, c) = pos(barrel, "a", 0);
    g.expect(
        "src/index.ts",
        "src/x.ts#a@1",
        "references",
        "exact",
        ("src/index.ts", l, c),
    );
    assert!(g
        .between("src/index.ts", "src/x.ts#a@1", "imports")
        .is_empty());
}

#[test]
fn ts_dynamic_import_with_binding_resolves_to_the_def() {
    let user =
        "export async function load() {\n  const { a } = await import(\"./x\");\n  return a;\n}\n";
    let agent = open_all(&[("src/x.ts", X_TS), ("src/user.ts", user)]);
    let g = build(&agent, None);
    let edges = g.between("src/user.ts", "src/x.ts#a@1", "imports");
    assert!(
        edges.iter().any(|e| e.line == 2 && e.conf == "exact"),
        "{edges:?}"
    );
}

#[test]
fn ts_bare_dynamic_import_is_file_to_file() {
    let user = "export function load() {\n  return import(\"./x\");\n}\n";
    let agent = open_all(&[("src/x.ts", X_TS), ("src/user.ts", user)]);
    let g = build(&agent, None);
    let edges = g.between("src/user.ts", "src/x.ts", "imports");
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!(
        (
            edges[0].path.as_str(),
            edges[0].line,
            edges[0].conf.as_str()
        ),
        ("src/user.ts", 2, "exact")
    );
}

#[test]
fn ts_side_effect_import_has_no_edge_today() {
    // the engine does not model `import "./x"` (no import symbol, no
    // dependency), so the graph must not invent an edge
    let user = "import \"./x\";\nexport const k = 1;\n";
    let agent = open_all(&[("src/x.ts", X_TS), ("src/user.ts", user)]);
    let g = build(&agent, None);
    let out: Vec<_> = g
        .edges()
        .into_iter()
        .filter(|e| e.kind != "contains" && e.from.starts_with("src/user.ts"))
        .collect();
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn rust_use_imports_the_def() {
    let a = "pub fn helper() -> i32 { 1 }\n";
    let b = "use crate::a::helper;\nfn run() -> i32 { helper() }\n";
    let agent = open_all(&[("src/a.rs", a), ("src/b.rs", b)]);
    let g = build(&agent, None);
    let (l, c) = pos(b, "helper", 0);
    g.expect(
        "src/b.rs",
        "src/a.rs#helper@1",
        "imports",
        "exact",
        ("src/b.rs", l, c),
    );
}

#[test]
fn python_from_import_imports_the_def() {
    let store = "class Store:\n    pass\n";
    let app = "from store import Store\n\ns = Store()\n";
    let agent = open_all(&[("store.py", store), ("app.py", app)]);
    let g = build(&agent, None);
    let edges = g.between("app.py", "store.py#Store@1", "imports");
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!((edges[0].line, edges[0].conf.as_str()), (1, "exact"));
}

#[test]
fn go_cross_package_call_also_has_an_import_edge() {
    use cortex_agent::Agent;
    let root = std::env::temp_dir().join(format!("cortex_cg_go_imp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, text) in [
        ("go.mod", "module example.com/m\n\ngo 1.22\n"),
        ("internal/a/a.go", "package a\n\nfunc Fn() int { return 1 }\n"),
        ("internal/b/b.go", "package b\n\nimport \"example.com/m/internal/a\"\n\nfunc Run() int { return a.Fn() }\n"),
    ] {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let g = build(&agent, root.to_str());
    let _ = std::fs::remove_dir_all(&root);
    let b_src =
        "package b\n\nimport \"example.com/m/internal/a\"\n\nfunc Run() int { return a.Fn() }\n";
    let (l, c) = pos(b_src, "Fn", 0);
    let calls: Vec<_> = g
        .of_kind("calls")
        .into_iter()
        .filter(|e| e.from.ends_with("b.go#Run@5") && e.to.ends_with("a.go#Fn@3"))
        .collect();
    assert_eq!(calls.len(), 1, "{:#?}", g.edges());
    assert_eq!(
        (calls[0].line, calls[0].col, calls[0].conf.as_str()),
        (l, c, "exact")
    );
    let (il, ic) = pos(b_src, "\"example.com", 0);
    let imports: Vec<_> = g
        .of_kind("imports")
        .into_iter()
        .filter(|e| e.from.ends_with("b.go") && e.to.ends_with("internal/a/a.go"))
        .collect();
    assert_eq!(imports.len(), 1, "{:#?}", g.edges());
    assert_eq!(
        (imports[0].line, imports[0].col, imports[0].conf.as_str()),
        (il, ic, "exact")
    );
    assert!(imports[0].path.ends_with("b.go"), "{:?}", imports[0]);
}
