// type parameters are in scope across the whole parameter list (later
// defaults and constraints may name earlier ones) and the declaration body,
// including call signatures inside an interface.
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
fn call_signature_default_names_interface_param() {
    let src = "export type Env = { a: 1 };\n\
export type H<E extends Env> = E;\n\
export interface Handler<E extends Env = Env> {\n\
  <P extends string = 'a', E2 extends Env = E>(h: H<E2>): H<E>;\n\
}\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
}

#[test]
fn second_overload_reuses_param_names() {
    let src = "export type Env = { a: 1 };\n\
export type H<E extends Env, P> = [E, P];\n\
export interface Handler<E extends Env = Env, CP extends string = 'a'> {\n\
  <P extends string = CP, E2 extends Env = E>(h: H<E2, P>): H<E, P>;\n\
  <P extends string = CP, I extends Env = Env, E2 extends Env = E>(h: H<E2, P>, i: I): H<E, P>;\n\
}\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
}

#[test]
fn later_param_default_names_earlier_param_in_function() {
    let src = "export type Env = { a: 1 };\n\
export function f<E extends Env, E2 extends Env = E>(x: E2): E { return x as any; }\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
}

#[test]
fn interface_param_used_in_call_signature_return() {
    let src = "export type Env = { a: 1 };\n\
export type Out<A, B> = [A, B];\n\
export interface Handler<E extends Env = Env, S = {}> {\n\
  <E2 extends Env = E>(h: E2): Out<E, S>;\n\
}\n";
    assert_eq!(diags("a.ts", src), Vec::<String>::new());
}

#[test]
fn undeclared_type_still_unresolved() {
    let src = "export interface Handler<E = {}> {\n  <E2 = E>(h: E2): Missing<E>;\n}\n";
    let got = diags("a.ts", src);
    assert!(got.iter().any(|m| m.contains("`Missing`")), "{got:?}");
}
