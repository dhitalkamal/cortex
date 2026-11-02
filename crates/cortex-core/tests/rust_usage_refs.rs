// rust uses that are not calls or paths: a fn passed as a value, a const in an
// expression, names inside macro arguments and `{name}` format captures, and
// the head of `Type::Variant { .. }`. they count as uses, so nothing they use
// is reported unused; an unknown one stays silent (macros can hold anything).
use cortex_core::Engine;

// every diagnostic message (graph inspections plus the param lint) for a
// whole-program load, where top-level unused detection is on.
fn messages(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    );
    engine.diagnostics().into_iter().map(|d| d.message).collect()
}

#[test]
fn fn_values_and_consts_in_expressions_are_uses() {
    let msgs = messages(&[(
        "src/lib.rs",
        "const LIMIT: usize = 3;\n\
         fn render_a() -> usize { 1 }\n\
         fn render_b() -> usize { 2 }\n\
         pub fn run() -> usize {\n\
         \x20   let forms = [render_a, render_b];\n\
         \x20   forms.iter().map(|f| f()).sum::<usize>() + LIMIT\n\
         }\n",
    )]);
    assert!(msgs.is_empty(), "unexpected: {msgs:?}");
}
