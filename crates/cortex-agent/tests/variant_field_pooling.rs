// fields of a struct-like variant belong to their enum: two enums with a
// same-named variant must not pool their fields in find-usages.
use cortex_agent::Agent;

const A: &str = "pub enum SearchError {\n\
\x20   FilesystemIo { source: u8 },\n\
}\n\
fn mk(source: u8) -> SearchError {\n\
\x20   SearchError::FilesystemIo { source }\n\
}\n";

const B: &str = "pub enum Error {\n\
\x20   FilesystemIo { source: u8 },\n\
}\n\
fn mk(source: u8) -> Error {\n\
\x20   Error::FilesystemIo { source }\n\
}\n\
fn rd(e: Error) -> u8 {\n\
\x20   match e {\n\
\x20       Error::FilesystemIo { source } => source,\n\
\x20   }\n\
}\n";

fn usages(a: &Agent, file: u32, src: &str) -> Vec<(String, usize)> {
    let at = src.find("source:").unwrap();
    let mut v: Vec<_> = a
        .find_usages(file, at)
        .into_iter()
        .map(|l| (l.path, l.line))
        .collect();
    v.sort();
    v
}

fn agent() -> (Agent, u32, u32) {
    let mut a = Agent::new();
    let fa = a.open("src/a.rs", A);
    let fb = a.open("src/b.rs", B);
    (a, fa, fb)
}

#[test]
fn a_qualified_literal_of_another_enum_is_not_a_usage() {
    let (a, fa, _) = agent();
    let got = usages(&a, fa, A);
    assert!(got.iter().all(|(p, _)| p == "src/a.rs"), "{got:?}");
    assert!(got.iter().any(|(_, l)| *l == 5), "{got:?}");
}

#[test]
fn the_other_enums_literal_and_pattern_still_count() {
    let (a, _, fb) = agent();
    let got = usages(&a, fb, B);
    assert!(got.iter().all(|(p, _)| p == "src/b.rs"), "{got:?}");
    assert!(got.iter().any(|(_, l)| *l == 5), "{got:?}");
    assert!(got.iter().any(|(_, l)| *l == 9), "{got:?}");
}
