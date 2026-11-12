// top-level unused-detection, enabled only in whole-program mode (a project
// loaded via load_files/load_project). safety is the point: it flags a private,
// unused, un-attributed top-level function or type, and nothing else. exported
// api, entry points, attributed items (#[test]), methods, and anything used are
// all left alone.
use cortex_core::Engine;

// true if some diagnostic flags `name` (backticked to avoid matching the word
// "unused" itself, whose substring "used" would collide with a var named `used`).
fn has_unused(engine: &Engine, name: &str) -> bool {
    let needle = format!("`{name}`");
    engine
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("unused") && d.message.contains(&needle))
}

#[test]
fn flags_private_unused_toplevel_in_whole_program_mode() {
    let src = "pub fn alive() -> i32 { used() }\n\
fn used() -> i32 { 0 }\n\
fn dead() -> i32 { 0 }\n\
fn main() {}\n\
#[test]\nfn a_test() {}\n\
struct DeadType {}\n\
struct LiveType {}\n\
fn take(x: LiveType) -> LiveType { x }\n";
    let mut engine = Engine::new();
    engine.load_files(vec![("a.rs".to_string(), src.to_string())]);

    // a private, unused, un-attributed function and a private unused type: flagged.
    assert!(
        has_unused(&engine, "dead"),
        "private unused fn should be flagged"
    );
    assert!(
        has_unused(&engine, "DeadType"),
        "private unused type should be flagged"
    );

    // everything safe is left alone.
    assert!(!has_unused(&engine, "alive"), "pub api not flagged");
    assert!(
        !has_unused(&engine, "used"),
        "a used private fn not flagged"
    );
    assert!(!has_unused(&engine, "main"), "entry point not flagged");
    assert!(!has_unused(&engine, "a_test"), "#[test] item not flagged");
    assert!(!has_unused(&engine, "LiveType"), "a used type not flagged");
}

#[test]
fn does_not_flag_toplevel_without_whole_program_mode() {
    // opened by hand (open-world): a top-level unused could still be used in a
    // file not opened, so it must NOT be flagged.
    let mut engine = Engine::new();
    engine.open("a.rs", "fn dead() -> i32 { 0 }\n");
    assert!(!has_unused(&engine, "dead"));
}

#[test]
fn ts_flags_non_exported_unused_function() {
    let src = "export function api() { return 0; }\n\
function helper() { return 1; }\n";
    let mut engine = Engine::new();
    engine.load_files(vec![("t.ts".to_string(), src.to_string())]);

    // a non-exported, unused top-level function is dead across the whole program.
    assert!(has_unused(&engine, "helper"));
    // the exported one is api surface, never flagged.
    assert!(!has_unused(&engine, "api"));
}

#[test]
fn does_not_flag_methods() {
    // a private method may satisfy a trait/interface and be called dynamically,
    // so methods are excluded from top-level unused-detection.
    let src = "struct S {}\nimpl S { fn m(&self) -> i32 { 0 } }\n";
    let mut engine = Engine::new();
    engine.load_files(vec![("a.rs".to_string(), src.to_string())]);
    assert!(!has_unused(&engine, "m"));
}
