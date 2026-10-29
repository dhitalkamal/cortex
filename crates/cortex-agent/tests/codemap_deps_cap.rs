// tests for the cap of 5 entries on each module's "depends on:" line.
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-depscap-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn map_of(root: &Path) -> String {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent.codemap(root.to_str().unwrap())
}

// project with modules dep1..depN plus one importer module "app" using all n
fn project_importing(tag: &str, n: usize) -> PathBuf {
    let root = scratch(tag);
    let mut imports = String::new();
    for i in 1..=n {
        put(
            &root,
            &format!("dep{i}/m.py"),
            &format!("def f{i}():\n    return {i}\n"),
        );
        imports.push_str(&format!("from dep{i}.m import f{i}\n"));
    }
    // edges come from usages, so the importer must call every imported name
    let calls: Vec<String> = (1..=n).map(|i| format!("f{i}()")).collect();
    let body = format!("{imports}\ndef run():\n    return {}\n", calls.join(" + "));
    put(&root, "app/main.py", &body);
    root
}

// the depends-on line of the named module block
fn deps_line(map: &str, module: &str) -> String {
    let header = format!("module {module}");
    let mut lines = map.lines().skip_while(|l| *l != header);
    lines
        .find(|l| l.starts_with("depends on:"))
        .unwrap_or_else(|| panic!("no depends line for {module}: {map}"))
        .to_string()
}

#[test]
fn eight_deps_show_first_five_and_more_suffix() {
    let map = map_of(&project_importing("eight", 8));
    assert_eq!(
        deps_line(&map, "app"),
        "depends on: dep1, dep2, dep3, dep4, dep5 (3 more)",
        "{map}"
    );
}

#[test]
fn exactly_five_deps_have_no_suffix() {
    let map = map_of(&project_importing("five", 5));
    assert_eq!(
        deps_line(&map, "app"),
        "depends on: dep1, dep2, dep3, dep4, dep5",
        "{map}"
    );
}

#[test]
fn two_deps_keep_existing_format() {
    let map = map_of(&project_importing("two", 2));
    assert_eq!(deps_line(&map, "app"), "depends on: dep1, dep2", "{map}");
}
