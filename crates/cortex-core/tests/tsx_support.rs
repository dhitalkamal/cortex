// tsx files: indexed by the workspace policy and parsed with a grammar that
// understands jsx, so definitions next to jsx expressions are still found.
use cortex_core::{workspace, Engine};

const APP_TSX: &str = "\
interface Props { t: string }
type Id = string
export function App() { return <div><Child x={1} /></div>; }
export const Card = (p: Props) => <span>{p.t}</span>;
";

#[test]
fn should_index_accepts_tsx_files() {
    assert!(workspace::should_index("src/App.tsx"));
    assert!(workspace::should_index("a/b/Card.tsx"));
    // ignored directories still win over the extension.
    assert!(!workspace::should_index("node_modules/x/App.tsx"));
}

#[test]
fn tsx_file_loads_and_finds_all_definitions() {
    let mut engine = Engine::new();
    let loaded = engine.load_files(vec![("App.tsx".to_string(), APP_TSX.to_string())]);
    assert_eq!(loaded, 1, "the tsx file is indexed");

    let file = engine.id_of("App.tsx").expect("tsx file is registered");
    let names: Vec<String> = engine
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.file == file)
        .map(|d| d.name)
        .collect();
    for want in ["App", "Card", "Props", "Id"] {
        assert!(
            names.iter().any(|n| n == want),
            "missing definition {want}, found {names:?}"
        );
    }
}
