// global types and values declared by typescript's lib.es*.d.ts resolve
// without a definition (PropertyKey, NoInfer, the *Constructor interfaces).
use cortex_core::Engine;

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

#[test]
fn es_lib_types_resolve() {
    let src = "export function f(k: PropertyKey, d: PropertyDescriptor, c: ErrorConstructor): NoInfer<string> {\n\
               \x20 const m: RegExpExecArray | null = null; const t: ObjectConstructor = Object; return String(k) + String(d) + String(c) + String(m) + String(t);\n}\n";
    for path in ["m.ts", "m.tsx"] {
        assert_eq!(messages_in(path, src), Vec::<String>::new(), "{path}");
    }
}

#[test]
fn es_lib_global_values_resolve() {
    let got = messages_in(
        "m.ts",
        "export const a = eval('1'); export const b = Atomics;\n",
    );
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn made_up_type_still_reported() {
    let got = messages_in("m.ts", "export const a: PropertyKeyy = 1;\n");
    assert_eq!(got.len(), 1, "{got:?}");
}
