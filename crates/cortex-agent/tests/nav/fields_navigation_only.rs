// struct fields are for navigation (goto, usages, rename, context), not for
// the compact project views: a struct with many fields must not add a row
// per field to the outline, overview or codemap.
use cortex_agent::Agent;

const SRC: &str = "pub struct Config {\n\
\x20   pub name: String,\n\
\x20   pub depth: usize,\n\
}\n\
impl Config {\n\
\x20   pub fn depth(&self) -> usize { self.depth }\n\
}\n";

fn agent() -> (Agent, u32) {
    let mut a = Agent::new();
    let f = a.open("src/lib.rs", SRC);
    (a, f)
}

#[test]
fn outline_lists_no_fields() {
    let (a, _) = agent();
    let kinds: Vec<(String, String)> = a.outline().into_iter().map(|d| (d.name, d.kind)).collect();
    assert!(!kinds.iter().any(|(_, k)| k == "field"), "{kinds:?}");
    assert!(kinds.iter().any(|(n, _)| n == "Config"), "{kinds:?}");
    // the same-named method is still there
    assert!(
        kinds.iter().any(|(n, k)| n == "depth" && k == "method"),
        "{kinds:?}"
    );
}

#[test]
fn overview_and_codemap_mention_no_fields() {
    let (a, _) = agent();
    let overview = serde_json::to_string(&a.overview()).unwrap();
    assert!(!overview.contains("\"field\""), "{overview}");
    let map = a.codemap("src");
    assert!(!map.contains("name:") && !map.contains(" field"), "{map}");
}

#[test]
fn context_and_goto_still_see_the_field() {
    let (a, f) = agent();
    let at = SRC.find("self.depth").unwrap() + "self.".len();
    let defs = a.goto_definition(f, at);
    assert_eq!(defs.len(), 1, "{defs:?}");
    assert_eq!(defs[0].line, 3, "the field line, not the method: {defs:?}");
}

// enum variants follow the same rule as fields
#[test]
fn outline_and_overview_list_no_variants() {
    let mut a = Agent::new();
    a.open("src/mode.rs", "pub enum Mode { Fast, Slow }\n");
    let kinds: Vec<String> = a.outline().into_iter().map(|d| d.kind).collect();
    assert!(!kinds.iter().any(|k| k == "variant"), "{kinds:?}");
    assert!(kinds.iter().any(|k| k == "enum"), "{kinds:?}");
    let overview = serde_json::to_string(&a.overview()).unwrap();
    assert!(!overview.contains("\"variant\""), "{overview}");
}
