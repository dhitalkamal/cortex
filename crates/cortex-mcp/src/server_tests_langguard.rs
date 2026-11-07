// guard: per-language counts in the manifest.json written by load_project
// equal the per-language counts of files on disk that should_index accepts.
use super::*;
use cortex_core::lang::Lang;
use cortex_core::workspace::{should_index, IGNORED_DIRS};
use std::collections::BTreeMap;

// (relative path, text): accepted files of every language, same stems,
// nested dirs, uppercase extensions, rejected files, skipped dirs.
const FILES: &[&str] = &[
    "a.rs",
    "src/deep/b.rs",
    "a.py",
    "pkg/b.py",
    "a.ts",
    "a.tsx",
    "a.js",
    "a.jsx",
    "web/b.ts",
    "web/types.d.ts",
    "web/c.tsx",
    "web/d.js",
    "web/e.jsx",
    "a.go",
    "go/b/b.go",
    "A.java",
    "java/p/B.java",
    "a.c",
    "a.h",
    "c/b.c",
    "a.cpp",
    "a.cc",
    "a.cxx",
    "a.hpp",
    "cpp/b.hh",
    "cpp/c.hxx",
    "a.rb",
    "rb/b.rb",
    "a.kt",
    "kt/b.kt",
    "kt/c.kts",
    "UP.RS",
    "UP.PY",
    "Mixed.Ts",
    "notes.txt",
    "README.md",
    "data.json",
    "noext",
    "a.rs.bak",
    ".hidden/x.rs",
    "src/.secret/y.go",
    "node_modules/m/index.js",
    "web/node_modules/n.ts",
    "target/debug/t.rs",
    "build/b.c",
    "vendor/v.go",
    "skip_me.py",
    "pkg/skip_me.py",
    "genout/g.rs",
    "src/genout/h.kt",
];

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("cortex-mcp-langguard-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// independent reference walk: dot dirs, IGNORED_DIRS and the fixture's
// ignored names are skipped, everything else goes through should_index
fn disk_accepted(dir: &std::path::Path, rel: &str, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if entry.path().is_dir() {
            if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_str()) || name == "genout" {
                continue;
            }
            disk_accepted(&entry.path(), &child, out);
        } else if name != "skip_me.py" && should_index(&child) {
            out.push(child);
        }
    }
}

fn count_by_lang<'a>(paths: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for p in paths {
        let lang = Lang::from_path(p).unwrap_or_else(|| panic!("no language for {p}"));
        *counts.entry(format!("{lang:?}")).or_insert(0) += 1;
    }
    counts
}

#[test]
fn manifest_language_counts_equal_disk_counts() {
    let root = scratch("root");
    for rel in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x\n").unwrap();
    }
    std::fs::write(
        root.join(format!(".{}", "gitignore")),
        "skip_me.py\ngenout/\n",
    )
    .unwrap();
    let cache = scratch("cache");
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();

    let text = std::fs::read_to_string(cache.join("manifest.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let in_manifest: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["path"].as_str().unwrap())
        .collect();
    let mut disk = Vec::new();
    disk_accepted(&root, "", &mut disk);

    let actual = count_by_lang(in_manifest.iter().copied());
    let expected = count_by_lang(disk.iter().map(String::as_str));
    assert_eq!(actual, expected, "manifest per-language counts");
    // the six supported languages; java, c, c++, ruby and kotlin files are
    // in the fixture but switched off
    assert_eq!(
        expected.len(),
        6,
        "fixture must cover the supported languages"
    );
    assert_eq!(in_manifest.len(), disk.len());
}
