//! the project walk must read jsconfig.json and any tsconfig*.json or
//! jsconfig*.json (bases like tsconfig.base.json), so aliases resolve end to
//! end on a real directory tree.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// a unique temp directory for this test run, cleaned up at the end.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_wc_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

const BUTTON: &str = "export function Button() { return 1; }\n";
const USE: &str = "import { Button } from '@/ui/button';\nexport const x = Button();\n";

// usage count of the Button defined in `rel`
fn uses(agent: &Agent, root: &Path, rel: &str) -> usize {
    let f = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    agent
        .find_usages(f, agent.locate(f, "Button").unwrap())
        .len()
}

#[test]
fn a_js_importer_resolves_through_a_jsconfig_read_by_the_walk() {
    let root = temp_root("jsconfig");
    write(
        &root,
        "jsconfig.json",
        r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }"#,
    );
    write(&root, "decoy/ui/button.js", BUTTON);
    write(&root, "src/ui/button.js", BUTTON);
    write(&root, "src/app.js", USE);
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert!(
        uses(&agent, &root, "src/ui/button.js") > 0,
        "alias via jsconfig"
    );
    assert_eq!(
        uses(&agent, &root, "decoy/ui/button.js"),
        0,
        "decoy matched"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_tsconfig_base_extended_by_a_nested_tsconfig_is_read_by_the_walk() {
    let root = temp_root("base");
    write(
        &root,
        "tsconfig.base.json",
        r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["web/src/*"] } } }"#,
    );
    write(
        &root,
        "web/tsconfig.json",
        r#"{ "extends": "../tsconfig.base.json" }"#,
    );
    write(&root, "decoy/ui/button.ts", BUTTON);
    write(&root, "web/src/ui/button.ts", BUTTON);
    write(&root, "web/app.ts", USE);
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert!(
        uses(&agent, &root, "web/src/ui/button.ts") > 0,
        "alias via the extended base"
    );
    assert_eq!(
        uses(&agent, &root, "decoy/ui/button.ts"),
        0,
        "decoy matched"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_jsconfig_base_extended_by_a_js_project_is_read_by_the_walk() {
    let root = temp_root("jsbase");
    write(
        &root,
        "jsconfig.base.json",
        r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }"#,
    );
    write(
        &root,
        "jsconfig.json",
        r#"{ "extends": "./jsconfig.base.json" }"#,
    );
    write(&root, "decoy/ui/button.js", BUTTON);
    write(&root, "src/ui/button.js", BUTTON);
    write(&root, "src/app.js", USE);
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    assert!(
        uses(&agent, &root, "src/ui/button.js") > 0,
        "alias via jsconfig base"
    );
    assert_eq!(
        uses(&agent, &root, "decoy/ui/button.js"),
        0,
        "decoy matched"
    );
    let _ = fs::remove_dir_all(&root);
}
