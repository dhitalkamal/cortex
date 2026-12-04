// goto-definition on a field name in a struct literal or pattern
// (`Config { glob: .. }`, `let Config { glob: g, .. }`) lands on the field.
// find-usages already resolved these through member refs; goto now asks them
// too, as a last fallback, so every earlier goto answer stays as it was.
use cortex_agent::Agent;

const A: &str = "pub struct Config { pub glob: String, pub depth: u8 }\n\
fn make(g: String) -> Config {\n\
\x20   let depth = 1;\n\
\x20   Config { glob: g, depth }\n\
}\n\
fn read(c: Config) -> String {\n\
\x20   let Config { glob: found, .. } = c;\n\
\x20   let _ = c.depth;\n\
\x20   found\n\
}\n";

// a second, unrelated `Config` with the same field name in another module
const B: &str = "pub struct Config { pub glob: u32 }\n\
fn other() -> Config { Config { glob: 1 } }\n";

fn agent() -> (Agent, u32, u32) {
    let mut a = Agent::new();
    let fa = a.open("src/a.rs", A);
    let fb = a.open("src/b.rs", B);
    (a, fa, fb)
}

fn goto(a: &Agent, file: u32, src: &str, needle: &str, off: usize) -> Vec<(String, usize)> {
    let at = src.find(needle).unwrap_or_else(|| panic!("{needle}")) + off;
    a.goto_definition(file, at)
        .into_iter()
        .map(|l| (l.path, l.line))
        .collect()
}

#[test]
fn a_literal_field_key_goes_to_the_field() {
    let (a, fa, _) = agent();
    assert_eq!(
        goto(&a, fa, A, "glob: g", 0),
        vec![("src/a.rs".to_string(), 1)]
    );
}

#[test]
fn a_pattern_field_key_goes_to_the_field() {
    let (a, fa, _) = agent();
    assert_eq!(
        goto(&a, fa, A, "glob: found", 0),
        vec![("src/a.rs".to_string(), 1)]
    );
}

#[test]
fn a_same_named_struct_elsewhere_is_not_a_target() {
    let (a, _, fb) = agent();
    assert_eq!(
        goto(&a, fb, B, "glob: 1", 0),
        vec![("src/b.rs".to_string(), 1)]
    );
}

#[test]
fn a_shorthand_field_keeps_answering_with_the_local() {
    let (a, fa, _) = agent();
    // `Config { glob: g, depth }`: `depth` is the local from `let depth = 1`
    assert_eq!(
        goto(&a, fa, A, "depth }", 0),
        vec![("src/a.rs".to_string(), 3)]
    );
}

#[test]
fn a_field_read_is_unchanged() {
    let (a, fa, _) = agent();
    assert_eq!(
        goto(&a, fa, A, "c.depth", 2),
        vec![("src/a.rs".to_string(), 1)]
    );
}
