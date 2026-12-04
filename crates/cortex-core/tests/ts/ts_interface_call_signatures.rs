// tree-sitter-typescript fails to parse generic call signatures that follow
// each other without a semicolon (hono's HandlerInterface): the next `<`
// reads as a comparison and the interface body turns into error nodes, which
// used to flag every type after it as unresolved.
use cortex_core::Engine;

fn diags(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("a.ts", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

const PRELUDE: &str = "export type Env = { a: 1 };\n\
export type Out<A, B> = [A, B];\n";

#[test]
fn consecutive_generic_call_signatures_without_semicolons() {
    let src = format!(
        "{PRELUDE}export interface Handler<E extends Env = Env, S = {{}}> {{\n\
  <P extends string = 'a', E2 extends Env = E>(h: P): Out<\n\
    E2,\n\
    S\n\
  >\n\
\n\
  <P extends string, I extends Env = E>(h: P, i: I): Out<\n\
    E,\n\
    S\n\
  >\n\
}}\n"
    );
    assert_eq!(diags(&src), Vec::<String>::new());
}

#[test]
fn comment_between_signatures() {
    let src = format!(
        "{PRELUDE}export interface Handler<E extends Env = Env> {{\n\
  <P extends string>(h: P): Out<E, P>\n\
\n\
  // second overload\n\
  /* block */\n\
  <P extends string, I extends Env = E>(h: P, i: I): Out<E, I>\n\
}}\n"
    );
    assert_eq!(diags(&src), Vec::<String>::new());
}

#[test]
fn plain_return_type_before_next_signature() {
    let src = format!(
        "{PRELUDE}export interface H<E> {{\n\
  <P extends string>(h: P): E\n\
  <P extends string>(h: P, i: E): E\n\
}}\n"
    );
    assert_eq!(diags(&src), Vec::<String>::new());
}

#[test]
fn real_unresolved_names_in_such_an_interface_still_flagged() {
    let src = "export interface H<E> {\n  <P extends string>(h: P): Missing<E>\n  <P extends string>(h: P, i: E): E\n}\n";
    let got = diags(src);
    assert!(got.iter().any(|m| m.contains("`Missing`")), "{got:?}");
}

#[test]
fn comparison_on_next_line_is_untouched() {
    // a value-level `<` at the start of a line is a comparison, not a signature
    let src = "export function f(a: number, b: number): boolean {\n  return a\n    < b\n}\n";
    assert_eq!(diags(src), Vec::<String>::new());
}
