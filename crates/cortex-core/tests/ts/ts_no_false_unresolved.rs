// valid ts/tsx constructs must not produce "unresolved" diagnostics. covers
// index signatures, re-exports, tuple labels, import-equals, mapped and
// conditional types, abstract classes, nested namespaces and web globals.
// made-up names must still be reported exactly once.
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
fn loaded_unresolved(files: &[(&str, &str)]) -> Vec<String> {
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
        .iter()
        .filter(|d| d.message.contains("unresolved"))
        .map(|d| d.message.clone())
        .collect()
}

// runs src as .ts and .tsx (or only .tsx), in both modes. returns the
// (label, messages) pairs that were not empty.
fn dirty(src: &str, tsx_only: bool) -> Vec<(String, Vec<String>)> {
    let paths: &[&str] = if tsx_only {
        &["m.tsx"]
    } else {
        &["m.ts", "m.tsx"]
    };
    let mut out = Vec::new();
    for p in paths {
        let a = open_unresolved(p, src);
        if !a.is_empty() {
            out.push((format!("open {p}: {src}"), a));
        }
        let b = loaded_unresolved(&[(p, src)]);
        if !b.is_empty() {
            out.push((format!("load {p}: {src}"), b));
        }
    }
    out
}

fn clean(src: &str) {
    assert_eq!(dirty(src, false), Vec::<(String, Vec<String>)>::new());
}

fn clean_tsx(src: &str) {
    assert_eq!(dirty(src, true), Vec::<(String, Vec<String>)>::new());
}

#[test]
fn index_signatures_are_not_unresolved() {
    clean("interface Dict { [key: string]: number }\n");
    clean("type D2 = { [k: string]: boolean };\n");
}

#[test]
fn reexports_are_not_unresolved() {
    clean("export { x } from \"./c\";\nexport { y as z } from \"./d\";\n");
    clean("export * from \"./e\";\n");
}

#[test]
fn reexports_across_loaded_files_are_not_unresolved() {
    let files = [
        (
            "a.ts",
            "export { x } from \"./c\";\nexport { y as z } from \"./d\";\nexport * from \"./e\";\n",
        ),
        ("c.ts", "export const x = 1;\n"),
        ("d.ts", "export const y = 2;\n"),
        ("e.ts", "export const w = 3;\n"),
    ];
    assert_eq!(loaded_unresolved(&files), Vec::<String>::new());
}

#[test]
fn tuple_labels_are_not_unresolved() {
    clean("type T = [a: number, b?: string];\n");
}

#[test]
fn import_equals_require_and_export_equals_are_not_unresolved() {
    clean("import x = require(\"x\");\nexport = x;\n");
}

#[test]
fn import_equals_namespace_alias_is_not_unresolved() {
    clean(
        "namespace A { export namespace B { export const C = 1 } }\n\
import Alias = A.B.C;\n",
    );
}

#[test]
fn mapped_types_are_not_unresolved() {
    clean("type RO<T> = { readonly [P in keyof T]?: T[P] };\n");
    clean("type M<T> = { [K in keyof T as string]: T[K] };\n");
}

#[test]
fn conditional_infer_is_not_unresolved() {
    clean("type El<T> = T extends (infer U)[] ? U : never;\n");
    clean("type R<T> = T extends (...a: any[]) => infer V ? V : never;\n");
}

#[test]
fn abstract_class_and_subclass_are_not_unresolved() {
    clean("abstract class Base { abstract m(): void }\nclass D extends Base { m() {} }\n");
}

#[test]
fn dotted_namespace_member_access_is_not_unresolved() {
    clean("namespace A.B { export const c = 1 }\nconst v = A.B.c;\n");
}

#[test]
fn web_globals_in_realistic_code_are_not_unresolved() {
    let snippets = [
        "const t = performance.now();",
        "const u = crypto.randomUUID();",
        "alert(1);",
        "const im = new Image();",
        "let e: MouseEvent;",
        "let k: KeyboardEvent;",
        "const ce = new CustomEvent(\"x\");",
        "const ro = new ResizeObserver(() => {});",
        "let i: HTMLInputElement;",
        "let d: HTMLDivElement;",
        "let h: HTMLElement;",
        "const sc = structuredClone({});",
        "queueMicrotask(() => {});",
        "const io = new IntersectionObserver(() => {});",
        "const mo = new MutationObserver(() => {});",
        "const ac = new AbortController();",
        "const fd = new FormData();",
        "const hd = new Headers();",
        "const rq = new Request(\"x\");",
        "const rs = new Response();",
        "const a1 = atob(\"x\");",
        "const b1 = btoa(\"x\");",
        "requestIdleCallback(() => {});",
        "const mm = matchMedia(\"x\");",
        "const cf = confirm(\"x\");",
        "const pr = prompt(\"x\");",
    ];
    let mut bad = Vec::new();
    for s in snippets {
        bad.extend(dirty(&format!("{s}\n"), false));
    }
    assert_eq!(bad, Vec::<(String, Vec<String>)>::new());
}

#[test]
fn jsx_element_type_is_not_unresolved() {
    clean_tsx("let j: JSX.Element;\n");
}

#[test]
fn made_up_namespace_call_is_reported_once() {
    for p in ["m.ts", "m.tsx"] {
        let got = open_unresolved(p, "Nope.x();\n");
        assert_eq!(got.len(), 1, "{p}: {got:?}");
        assert!(got[0].contains("unresolved reference"), "{p}: {got:?}");
    }
}

#[test]
fn made_up_function_call_is_reported_once() {
    for p in ["m.ts", "m.tsx"] {
        let got = open_unresolved(p, "nope();\n");
        assert_eq!(got.len(), 1, "{p}: {got:?}");
        assert!(got[0].contains("unresolved reference"), "{p}: {got:?}");
    }
}
