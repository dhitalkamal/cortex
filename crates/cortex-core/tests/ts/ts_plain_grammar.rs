// plain .ts files must keep the typescript grammar: an angle-bracket type
// assertion is legal there (it is a syntax error under the tsx grammar), so
// definitions after it must still be found.
use cortex_core::Engine;

const TS_SRC: &str = "\
export function before() { return 0; }
export const v = <Foo>x;
export function after() { return 1; }
";

#[test]
fn ts_file_accepts_angle_bracket_type_assertion() {
    let mut engine = Engine::new();
    let loaded = engine.load_files(vec![("a.ts".to_string(), TS_SRC.to_string())]);
    assert_eq!(loaded, 1, "the ts file is indexed");

    let file = engine.id_of("a.ts").expect("ts file is registered");
    let names: Vec<String> = engine
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.file == file)
        .map(|d| d.name)
        .collect();
    for want in ["before", "after"] {
        assert!(
            names.iter().any(|n| n == want),
            "missing definition {want}, found {names:?}"
        );
    }
}
