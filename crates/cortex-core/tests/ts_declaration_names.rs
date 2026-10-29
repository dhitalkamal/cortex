// declaration names that are not bound as symbols (generators, class
// expressions, ambient declarations, enum member and namespace-qualified
// types) must not be reported as unresolved references. made-up names must
// still be reported exactly once.
use cortex_core::Engine;

// "unresolved" messages from single-file mode (open).
fn open_unresolved(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open(path, src);
    engine
        .graph()
        .diagnostics()
        .iter()
        .filter(|d| d.message.contains("unresolved"))
        .map(|d| d.message.clone())
        .collect()
}

// "unresolved" messages from whole-program mode (load_files).
fn loaded_unresolved(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
        .graph()
        .diagnostics()
        .iter()
        .filter(|d| d.message.contains("unresolved"))
        .map(|d| d.message.clone())
        .collect()
}

// runs src as .ts and .tsx in both modes. returns the (label, messages)
// pairs that were not empty.
fn dirty(src: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for p in ["m.ts", "m.tsx"] {
        let a = open_unresolved(p, src);
        if !a.is_empty() {
            out.push((format!("open {p}: {src}"), a));
        }
        let b = loaded_unresolved(p, src);
        if !b.is_empty() {
            out.push((format!("load {p}: {src}"), b));
        }
    }
    out
}

fn clean(src: &str) {
    assert_eq!(dirty(src), Vec::<(String, Vec<String>)>::new());
}

#[test]
fn async_generator_name_is_not_unresolved() {
    clean("async function* ag() { yield 1; }\n");
}

#[test]
fn generator_used_in_for_of_is_not_unresolved() {
    clean("function* g() {}\nfor (const x of g()) { x.y; }\n");
}

#[test]
fn exported_generator_is_not_unresolved() {
    clean("export function* g2() {}\ng2();\n");
}

#[test]
fn named_class_expression_self_reference_is_not_unresolved() {
    clean("const e = class Named { m() { return Named.x; } };\n");
}

#[test]
fn ambient_function_is_not_unresolved() {
    clean("declare function f(): void;\nf();\n");
}

#[test]
fn ambient_const_is_not_unresolved() {
    clean("declare const __DEV__: boolean;\n__DEV__.x;\n");
}

#[test]
fn ambient_class_is_not_unresolved() {
    clean("declare class K {}\nnew K();\n");
}

#[test]
fn enum_member_type_is_not_unresolved() {
    clean("enum E { A, B }\ntype T = E.B;\nlet v: T;\nE.A.x;\n");
}

#[test]
fn namespace_qualified_type_is_not_unresolved() {
    clean("namespace N { export interface I { a: number } }\nlet i: N.I;\n");
}

#[test]
fn external_module_namespace_type_is_not_unresolved() {
    clean("import * as ns from \"x\";\nlet t: ns.T;\n");
}

#[test]
fn made_up_base_is_reported_once() {
    for p in ["m.ts", "m.tsx"] {
        let got = open_unresolved(p, "Nope.x;\n");
        assert_eq!(got.len(), 1, "{p}: {got:?}");
        assert!(got[0].contains("unresolved reference"), "{p}: {got:?}");
    }
}

#[test]
fn made_up_call_is_reported_once() {
    for p in ["m.ts", "m.tsx"] {
        let got = open_unresolved(p, "nope();\n");
        assert_eq!(got.len(), 1, "{p}: {got:?}");
        assert!(got[0].contains("unresolved reference"), "{p}: {got:?}");
    }
}
