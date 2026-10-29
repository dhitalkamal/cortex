// tests that the codemap rolls deep directories up into their parent area when
// the full module list would not fit, instead of truncating alphabetically.
use std::path::{Path, PathBuf};

use cortex_agent::codemap::MAX_CHARS;
use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cmroll-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const FEATURES: usize = 300;

// 300 feature dirs (too many to list in 8000 chars), a heavily used zlib/core,
// and small lib/, scripts/, tests/ areas. every feature has 2 files; the first
// 60 features import zlib/core
fn fixture(root: &Path) {
    for i in 0..FEATURES {
        let dir = format!("src/features/feat{i:03}");
        let imp = if i < 60 {
            "from zlib.core.base import base_fn\n\n"
        } else {
            ""
        };
        put(
            root,
            &format!("{dir}/model.py"),
            &format!("{imp}def model_{i:03}():\n    return {i}\n"),
        );
        put(
            root,
            &format!("{dir}/view.py"),
            &format!("def view_{i:03}():\n    return {i}\n"),
        );
    }
    // zlib sorts after src, so alphabetical truncation would drop it
    put(root, "zlib/core/base.py", "def base_fn():\n    return 1\n");
    put(
        root,
        "zlib/core/extra.py",
        "def extra_fn():\n    return 2\n",
    );
    put(root, "zlib/core/more.py", "def more_fn():\n    return 3\n");
    put(root, "lib/misc.py", "def misc():\n    return 0\n");
    put(root, "scripts/run.py", "def run():\n    return 0\n");
    put(root, "tests/test_a.py", "def test_a():\n    return 0\n");
}

fn map_of(root: &Path) -> String {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent.codemap(root.to_str().unwrap())
}

// names of all `module X` entries, in output order
fn module_names(map: &str) -> Vec<&str> {
    map.lines()
        .filter_map(|l| l.strip_prefix("module "))
        .collect()
}

#[test]
fn big_project_fits_cap_without_truncation_marker() {
    let root = scratch("cap");
    fixture(&root);
    let map = map_of(&root);
    assert!(
        map.chars().count() <= MAX_CHARS,
        "len {}",
        map.chars().count()
    );
    assert!(!map.contains("[truncated"), "map was truncated");
}

#[test]
fn every_top_level_dir_has_an_entry() {
    let root = scratch("top");
    fixture(&root);
    let map = map_of(&root);
    let names = module_names(&map);
    for top in ["src", "lib", "scripts", "tests", "zlib"] {
        assert!(
            names
                .iter()
                .any(|n| *n == top || n.starts_with(&format!("{top}/"))),
            "no entry for top-level dir {top}: {} entries",
            names.len()
        );
    }
}

#[test]
fn feature_dirs_roll_up_into_one_entry_with_summed_files() {
    let root = scratch("roll");
    fixture(&root);
    let map = map_of(&root);
    let names = module_names(&map);
    assert!(
        names.contains(&"src/features"),
        "no rolled-up src/features entry: {} entries",
        names.len()
    );
    assert!(
        !names.iter().any(|n| n.starts_with("src/features/")),
        "feature dirs were listed individually"
    );
    // 300 dirs x 2 files
    assert!(
        map.contains("module src/features\nfiles: 600\n"),
        "rolled-up entry lacks summed file count"
    );
}

#[test]
fn rolled_up_entry_shows_top_defs_from_the_subtree() {
    let root = scratch("defs");
    fixture(&root);
    let map = map_of(&root);
    let block: Vec<&str> = map
        .lines()
        .skip_while(|l| *l != "module src/features")
        .take(4)
        .collect();
    assert_eq!(block.len(), 4, "no src/features block");
    let defs = block[2];
    assert!(
        defs.starts_with("top defs: ") && (defs.contains("model_") || defs.contains("view_")),
        "top defs not drawn from rolled-up dirs: {defs}"
    );
}

#[test]
fn heavily_depended_on_module_stays_its_own_entry() {
    let root = scratch("imp");
    fixture(&root);
    let map = map_of(&root);
    assert!(
        map.contains("module zlib/core\nfiles: 3\n"),
        "zlib/core (3 files, 60 dependents) was not kept as its own entry"
    );
}
