// generic call signatures separated only by a newline: the previous
// signature may end in an identifier or a tuple, not just a type argument
// list. a parse that fell into error nodes made later `<T>` arrows unresolved
// (hono's UseStateType).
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

#[test]
fn signatures_ending_in_identifier() {
    let src = "type U = {\n  <T>(i: T): T\n  <T>(i: T): T\n}\nexport const f = <T>(g: () => T): T => g()\n";
    assert_eq!(diags(src), Vec::<String>::new());
}

#[test]
fn signatures_ending_in_tuple() {
    let src = "type S<T> = (v: T) => void;\ntype U = {\n  <T>(i: T): [T, S<T>]\n  <T = undefined>(): [T | undefined, S<T | undefined>]\n}\nexport const f = <T>(g: () => T): T => g()\n";
    assert_eq!(diags(src), Vec::<String>::new());
}

#[test]
fn signatures_in_interface_ending_in_identifier() {
    let src = "export interface I {\n  <A>(a: A): A\n  <B>(b: B): B\n}\nexport const f = <T>(g: () => T): T => g()\n";
    assert_eq!(diags(src), Vec::<String>::new());
}

#[test]
fn missing_type_still_unresolved_after_signatures() {
    let src = "export type U = {\n  <T>(i: T): T\n  <T>(i: T): Missing\n}\n";
    let got = diags(src);
    assert!(got.iter().any(|m| m.contains("`Missing`")), "{got:?}");
}
