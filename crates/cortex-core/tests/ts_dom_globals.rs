// lib.dom / fetch / node globals and the deno and bun runtime objects are
// known without a definition in the project.
use cortex_core::Engine;

fn diags(path: &str, src: &str) -> Vec<String> {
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
fn fetch_lib_types_resolve() {
    let src = "export function f(\n\
  a: BodyInit, b: HeadersInit, c: RequestInfo, d: RequestCredentials,\n\
  e: ReadableStreamDefaultReader<Uint8Array>, g: RequestRedirect, h: BufferSource,\n\
  i: RequestCache, j: RequestMode, k: ReferrerPolicy,\n\
): void {}\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
}

#[test]
fn dom_node_and_crypto_param_types_resolve() {
    let src = "export function f(\n\
  a: NodeListOf<ChildNode>, b: CSSStyleSheet, c: RsaHashedImportParams, d: EcdsaParams,\n\
  e: EcKeyImportParams, g: RsaPssParams, h: MathMLElement, i: FormDataEvent,\n\
): void { caches.open('x'); addEventListener('fetch', () => {}); }\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
}

#[test]
fn deno_and_bun_are_runtime_globals() {
    let src = "export const a = Deno.env.get('X');\nexport const b = Bun.version;\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
    assert_eq!(diags("a.js", src), Vec::<String>::new());
}

#[test]
fn unknown_type_still_unresolved() {
    let got = diags("a.ts", "export function f(a: NotAThing): void {}\n");
    assert!(got.iter().any(|m| m.contains("`NotAThing`")), "{got:?}");
}
