// find-usages output must not depend on hash order: the same project gives
// the same list, in (file, position) order, on every run and machine.
use cortex_core::Engine;

#[test]
fn usages_come_back_in_file_then_position_order() {
    let mut files = vec![("src/lib.rs".to_string(), "pub fn target() {}\n".to_string())];
    for i in 0..24 {
        files.push((
            format!("src/m{i:02}.rs"),
            "use crate::target;\nfn a() { target(); }\nfn b() { target(); }\n".to_string(),
        ));
    }
    let mut engine = Engine::new();
    engine.load_files(files);
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|s| s.name == "target")
        .expect("def");
    let got: Vec<(u32, usize)> = engine
        .graph()
        .usages(&def)
        .iter()
        .map(|s| (s.file, s.start_byte))
        .collect();
    let mut sorted = got.clone();
    sorted.sort();
    assert_eq!(got.len(), 48);
    assert_eq!(got, sorted);
}

#[test]
fn imports_named_come_back_in_file_then_position_order() {
    let mut files = vec![("src/lib.rs".to_string(), "pub fn target() {}\n".to_string())];
    for i in 0..24 {
        files.push((
            format!("src/m{i:02}.rs"),
            "use crate::target;\n".to_string(),
        ));
    }
    let mut engine = Engine::new();
    engine.load_files(files);
    let got: Vec<(u32, usize)> = engine
        .graph()
        .imports_named("target")
        .iter()
        .map(|s| (s.file, s.start_byte))
        .collect();
    let mut sorted = got.clone();
    sorted.sort();
    assert_eq!(got.len(), 24);
    assert_eq!(got, sorted);
}
