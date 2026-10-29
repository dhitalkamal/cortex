// unused diagnostics with jsx: a component used only as a jsx element counts
// as used (top-level unused fn and unused import), a truly unused one is still
// reported. whole-program mode (load_files) is required for top-level unused.
use cortex_core::Engine;

// true if some diagnostic flags `name` as unused (backticked name match).
fn has_unused(engine: &Engine, name: &str) -> bool {
    let needle = format!("`{name}`");
    engine
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("unused") && d.message.contains(&needle))
}

fn load(path: &str, src: &str) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
}

const BUTTON_TSX: &str = "export function Button() { return <button/>; }\n";

#[test]
fn self_closing_jsx_use_counts_as_used_tsx() {
    let src = "function Child() { return <i/>; }\n\
export function App() { return <div><Child /></div>; }\n";
    let engine = load("App.tsx", src);
    assert!(!has_unused(&engine, "Child"), "Child used via <Child />");
}

#[test]
fn opening_element_jsx_use_counts_as_used_tsx() {
    let src = "function Child() { return <i/>; }\n\
export function App() { return <div><Child>x</Child></div>; }\n";
    let engine = load("App.tsx", src);
    assert!(
        !has_unused(&engine, "Child"),
        "Child used via <Child>x</Child>"
    );
}

#[test]
fn genuinely_unused_component_is_still_reported_tsx() {
    let src = "function Child() { return <i/>; }\n\
function Orphan() { return <b/>; }\n\
export function App() { return <div><Child /></div>; }\n";
    let engine = load("App.tsx", src);
    assert!(has_unused(&engine, "Orphan"), "Orphan is never used");
    assert!(!has_unused(&engine, "Child"), "Child is used");
}

#[test]
fn self_closing_jsx_use_counts_as_used_jsx() {
    let src = "function Child() { return <i/>; }\n\
export function App() { return <div><Child /></div>; }\n\
function Orphan() { return <b/>; }\n";
    let engine = load("App.jsx", src);
    assert!(!has_unused(&engine, "Child"), "Child used via <Child />");
    assert!(has_unused(&engine, "Orphan"), "Orphan is never used");
}

#[test]
fn import_used_only_as_jsx_element_is_not_unused() {
    let mut engine = Engine::new();
    engine.load_files(vec![
        ("Button.tsx".to_string(), BUTTON_TSX.to_string()),
        (
            "App.tsx".to_string(),
            "import { Button } from './Button';\n\
export function App() { return <div><Button /></div>; }\n"
                .to_string(),
        ),
    ]);
    assert!(!has_unused(&engine, "Button"), "import used via <Button />");
}
