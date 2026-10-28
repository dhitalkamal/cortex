// jsx files: indexed by the workspace policy and parsed with jsx support,
// so component definitions next to jsx expressions are still found.
use cortex_core::{workspace, Engine};

const APP_JSX: &str = "\
export function App() { return <div><Child x={1} /></div>; }
export const Card = (p) => <span>{p.t}</span>;
";

#[test]
fn should_index_accepts_jsx_files() {
    assert!(workspace::should_index("src/App.jsx"));
    assert!(workspace::should_index("a/b/Card.jsx"));
    // ignored directories still win over the extension.
    assert!(!workspace::should_index("node_modules/x/App.jsx"));
}

#[test]
fn jsx_file_loads_and_finds_all_definitions() {
    let mut engine = Engine::new();
    let loaded = engine.load_files(vec![("App.jsx".to_string(), APP_JSX.to_string())]);
    assert_eq!(loaded, 1, "the jsx file is indexed");

    let file = engine.id_of("App.jsx").expect("jsx file is registered");
    let names: Vec<String> = engine
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.file == file)
        .map(|d| d.name)
        .collect();
    for want in ["App", "Card"] {
        assert!(
            names.iter().any(|n| n == want),
            "missing definition {want}, found {names:?}"
        );
    }
}
