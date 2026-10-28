// cross-file resolution between .ts and .tsx: jsx element tags count as
// usages of the imported component, and tsx files resolve imports of .ts
// modules like any other typescript file.
use cortex_core::{Engine, Symbol};

const BUTTON_TSX: &str = "export function Button() { return <button/>; }\n";
const APP_TSX: &str = "\
import { Button } from './Button';
export function App() { return <div><Button /></div>; }
export function Other() { return <Button>hi</Button>; }
";

// resolve the first reference to `name` in `file`.
fn resolve_first(engine: &Engine, file: u32, name: &str) -> Vec<Symbol> {
    let r = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == file && r.name == name)
        .expect("reference not found");
    engine.graph().resolve(&r)
}

#[test]
fn import_of_tsx_component_resolves_to_defining_file() {
    let mut engine = Engine::new();
    let button = engine.open("Button.tsx", BUTTON_TSX);
    let app = engine.open("App.tsx", APP_TSX);

    let target = resolve_first(&engine, app, "Button");
    assert_eq!(target.len(), 1, "exactly one Button definition: {target:?}");
    assert_eq!(target[0].file, button);
}

#[test]
fn jsx_elements_are_usages_of_the_component() {
    let mut engine = Engine::new();
    engine.open("Button.tsx", BUTTON_TSX);
    let app = engine.open("App.tsx", APP_TSX);

    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "Button")
        .expect("Button definition");
    let usages = engine.graph().usages(&def);
    assert!(usages.iter().all(|u| u.file == app), "{usages:?}");
    // the import plus the self-closing and the opening element usage.
    assert_eq!(
        usages.len(),
        3,
        "import + <Button /> + <Button>: {usages:?}"
    );

    let self_closing = APP_TSX.find("<Button />").unwrap() + 1;
    let opening = APP_TSX.find("<Button>hi").unwrap() + 1;
    for at in [self_closing, opening] {
        assert!(
            usages.iter().any(|u| u.start_byte == at),
            "no usage at byte {at}: {usages:?}"
        );
    }
}

#[test]
fn tsx_file_resolves_import_of_ts_module() {
    let mut engine = Engine::new();
    let util = engine.open("util.ts", "export function helper() {}\n");
    engine.open("other.ts", "export function helper() {}\n"); // decoy
    let page = engine.open(
        "Page.tsx",
        "import { helper } from './util';\nexport function Page() { helper(); return <p/>; }\n",
    );

    let target = resolve_first(&engine, page, "helper");
    assert_eq!(target.len(), 1, "must pick util.helper only: {target:?}");
    assert_eq!(target[0].file, util);

    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "helper" && d.file == util)
        .expect("helper definition");
    let usages = engine.graph().usages(&def);
    assert!(
        usages.iter().any(|u| u.file == page),
        "call in Page.tsx missing: {usages:?}"
    );
}
