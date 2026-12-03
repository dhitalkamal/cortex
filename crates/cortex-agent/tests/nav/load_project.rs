// filesystem integration for whole-program loading: load a real directory tree
// and confirm the noise dirs are skipped and cross-file resolution works without
// opening any file by hand.
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// a unique temp directory for this test run, cleaned up at the end.
fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex_lp_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn load_project_indexes_sources_and_skips_noise() {
    let root = temp_root("basic");
    write(&root, "a.rs", "pub fn helper() -> i32 { 0 }\n");
    write(
        &root,
        "b.rs",
        "use crate::helper;\nfn run() -> i32 { helper() }\n",
    );
    write(&root, "README.md", "# docs\n");
    write(&root, "target/junk.rs", "fn dead() {}\n"); // build output, skipped
    write(&root, ".git/hook.py", "x = 1\n"); // vcs, skipped

    let mut agent = Agent::new();
    let loaded = agent.load_project(root.to_str().unwrap());

    // only a.rs and b.rs count; README.md, target/, and .git/ are excluded.
    assert_eq!(loaded, 2, "should index exactly the two real sources");

    // cross-file resolution: helper (defined in a.rs) is used once, from b.rs, plus the
    // `use` line that imports it - proof the whole program is visible though nothing was opened by hand.
    let helper = agent
        .outline()
        .into_iter()
        .find(|d| d.name == "helper")
        .expect("helper should be indexed");
    assert_eq!(helper.usage_count, 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn load_project_applies_tsconfig_path_aliases() {
    let root = temp_root("tsconfig");
    write(
        &root,
        "tsconfig.json",
        r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }"#,
    );
    let button = "export function Button() { return 1; }\n";
    write(&root, "decoy/button.ts", button);
    write(&root, "src/ui/button.ts", button);
    write(
        &root,
        "src/app.ts",
        "import { Button } from '@/ui/button';\nexport const x = Button();\n",
    );
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    let real = agent
        .id_of(root.join("src/ui/button.ts").to_str().unwrap())
        .unwrap();
    let decoy = agent
        .id_of(root.join("decoy/button.ts").to_str().unwrap())
        .unwrap();
    let uses = |f| {
        agent
            .find_usages(f, agent.locate(f, "Button").unwrap())
            .len()
    };
    assert!(uses(real) > 0, "alias should reach src/ui/button.ts");
    assert_eq!(uses(decoy), 0, "decoy must not be matched");
    let _ = fs::remove_dir_all(&root);
}
