// tests that a rolled-up codemap entry ends with a `contains:` line naming all
// of its direct child directories, sorted, so ranked-out children stay findable.
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cmcont-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// 60 child dir names under src/features (the contains cap), created in a
// scrambled order (37 is coprime with 57) so creation order is not sorted order
fn child_names() -> Vec<String> {
    let mut names: Vec<String> = (0..57)
        .map(|i| format!("area{:03}", (i * 37) % 57))
        .collect();
    names.extend(["placements", "dashboard", "admin"].map(String::from));
    names
}

// 60 feature dirs with 2 files each and long def names (too much to list in
// 8000 chars, so src/features is rolled up), one
// grandchild dir under area007, and a small lib/ area that is never rolled into
fn fixture(root: &Path) {
    for (i, name) in child_names().iter().enumerate() {
        put(
            root,
            &format!("src/features/{name}/model.py"),
            &format!(
                "def model_handler_with_a_rather_long_descriptive_name_{i:03}():\n    return {i}\n"
            ),
        );
        put(
            root,
            &format!("src/features/{name}/view.py"),
            &format!(
                "def view_handler_with_a_rather_long_descriptive_name_{i:03}():\n    return {i}\n"
            ),
        );
    }
    // a grandchild must not show up in the contains line of src/features
    put(
        root,
        "src/features/area007/inner/deep.py",
        "def deep():\n    return 0\n",
    );
    put(root, "lib/misc.py", "def misc():\n    return 0\n");
}

fn map_of(root: &Path) -> String {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent.codemap(root.to_str().unwrap())
}

// the lines of one `module <name>` entry, up to the next entry
fn entry<'a>(map: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("module {name}");
    map.lines()
        .skip_while(|l| *l != header)
        .enumerate()
        .take_while(|(i, l)| *i == 0 || !l.starts_with("module "))
        .map(|(_, l)| l)
        .collect()
}

fn sorted_children() -> Vec<String> {
    let mut names = child_names();
    names.sort();
    names
}

#[test]
fn rolled_up_entry_ends_with_contains_line_naming_all_children_sorted() {
    let root = scratch("all");
    fixture(&root);
    let map = map_of(&root);
    let lines = entry(&map, "src/features");
    assert!(!lines.is_empty(), "no src/features entry");
    let expected = format!("contains: {}", sorted_children().join(", "));
    assert_eq!(lines.last().copied(), Some(expected.as_str()));
}

#[test]
fn contains_line_comes_right_after_the_depends_on_line() {
    let root = scratch("order");
    fixture(&root);
    let map = map_of(&root);
    let lines = entry(&map, "src/features");
    assert_eq!(lines.len(), 5, "entry shape: {lines:?}");
    assert!(lines[3].starts_with("depends on: "), "line 4: {}", lines[3]);
    assert!(lines[4].starts_with("contains: "), "line 5: {}", lines[4]);
}

#[test]
fn contains_line_lists_names_not_creation_order() {
    let root = scratch("sorted");
    fixture(&root);
    let map = map_of(&root);
    let lines = entry(&map, "src/features");
    let line = lines.last().copied().unwrap_or("");
    let listed: Vec<&str> = line
        .strip_prefix("contains: ")
        .unwrap_or("")
        .split(", ")
        .collect();
    // admin sorts first and placements last though created near the end
    assert_eq!(listed.first().copied(), Some("admin"), "line: {line}");
    assert_eq!(listed.last().copied(), Some("placements"), "line: {line}");
    assert!(listed.is_sorted(), "contains list not sorted");
}

#[test]
fn contains_line_names_direct_children_only() {
    let root = scratch("direct");
    fixture(&root);
    let map = map_of(&root);
    let lines = entry(&map, "src/features");
    let line = lines.last().copied().unwrap_or("");
    assert!(line.starts_with("contains: "), "no contains line: {line}");
    // area007 has a grandchild named inner, which belongs to area007 not features
    assert!(!line.contains("inner"), "grandchild listed: {line}");
    assert!(line.contains("area007"), "child area007 missing");
}

#[test]
fn entry_never_rolled_into_has_no_contains_line() {
    let root = scratch("plain");
    fixture(&root);
    let map = map_of(&root);
    // lib is a single flat dir, so nothing was merged into it
    let lines = entry(&map, "lib");
    assert!(!lines.is_empty(), "no lib entry");
    assert!(
        !lines.iter().any(|l| l.starts_with("contains:")),
        "lib entry: {lines:?}"
    );
}

// the contains line is capped: more than 60 children list the first 60 sorted
// plus ` (N more)`, 60 or fewer list everything with no suffix.

// zero-padded names so name order equals numeric order
fn kid_names(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("kid{i:03}")).collect()
}

// n feature dirs with long def names so the listing cannot fit in 8000 chars
// and src/features is rolled up even at 60 children
fn capped_fixture(root: &Path, n: usize) {
    for (i, name) in kid_names(n).iter().enumerate() {
        for f in ["model", "view"] {
            put(
                root,
                &format!("src/features/{name}/{f}.py"),
                &format!(
                    "def {f}_handler_with_a_rather_long_descriptive_name_{i:03}():\n    return {i}\n"
                ),
            );
        }
    }
}

// the contains line of the src/features entry, if the entry has one
fn features_contains(map: &str) -> Option<String> {
    entry(map, "src/features")
        .into_iter()
        .find(|l| l.starts_with("contains: "))
        .map(String::from)
}

#[test]
fn hundred_children_list_first_sixty_then_forty_more() {
    let root = scratch("hundred");
    capped_fixture(&root, 100);
    let expected = format!("contains: {} (40 more)", kid_names(60).join(", "));
    assert_eq!(features_contains(&map_of(&root)), Some(expected));
}

#[test]
fn sixty_one_children_list_sixty_then_one_more() {
    let root = scratch("sixtyone");
    capped_fixture(&root, 61);
    let expected = format!("contains: {} (1 more)", kid_names(60).join(", "));
    assert_eq!(features_contains(&map_of(&root)), Some(expected));
}

#[test]
fn exactly_sixty_children_list_all_without_suffix() {
    let root = scratch("sixty");
    capped_fixture(&root, 60);
    let expected = format!("contains: {}", kid_names(60).join(", "));
    assert_eq!(features_contains(&map_of(&root)), Some(expected));
}
