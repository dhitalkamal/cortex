// guard: per-language count of files loaded by Agent::load_project equals the
// per-language count of files on disk that should_index accepts, on an
// adversarial fixture (same stems, nested dirs, rejected and skipped files).
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;
use cortex_core::lang::Lang;
use cortex_core::workspace::{should_index, IGNORED_DIRS};

// fixture files: (relative path, text). Includes accepted files in every
// language, same-stem siblings, nested dirs, uppercase extensions, rejected
// files, and files the walker skips (dot dirs, IGNORED_DIRS, ignore file).
const FILES: &[(&str, &str)] = &[
    ("a.rs", "fn a() {}\n"),
    ("src/deep/er/b.rs", "fn b() {}\n"),
    ("src/lib.rs", "pub fn l() {}\n"),
    ("a.py", "def a():\n    pass\n"),
    ("pkg/sub/b.py", "def b():\n    pass\n"),
    ("pkg/c.py", "def c():\n    pass\n"),
    ("a.ts", "export function a() {}\n"),
    ("a.tsx", "export function A() { return null }\n"),
    ("a.js", "function a() {}\n"),
    ("a.jsx", "function A() { return null }\n"),
    ("web/b.ts", "export function b() {}\n"),
    ("web/types.d.ts", "export declare function t(): void;\n"),
    ("web/c.tsx", "export function C() { return null }\n"),
    ("web/d.js", "function d() {}\n"),
    ("web/e.jsx", "function E() { return null }\n"),
    ("a.go", "package a\n\nfunc A() {}\n"),
    ("go/b/b.go", "package b\n\nfunc B() {}\n"),
    ("A.java", "class A {}\n"),
    ("java/p/B.java", "class B {}\n"),
    ("a.c", "int a(void) { return 0; }\n"),
    ("a.h", "int a(void);\n"),
    ("c/b.c", "int b(void) { return 0; }\n"),
    ("a.cpp", "int a() { return 0; }\n"),
    ("a.cc", "int a2() { return 0; }\n"),
    ("a.cxx", "int a3() { return 0; }\n"),
    ("a.hpp", "int a();\n"),
    ("cpp/b.hh", "int b();\n"),
    ("cpp/c.hxx", "int c();\n"),
    ("a.rb", "def a; end\n"),
    ("rb/b.rb", "def b; end\n"),
    ("a.kt", "fun a() {}\n"),
    ("kt/b.kt", "fun b() {}\n"),
    ("kt/c.kts", "val c = 1\n"),
    // uppercase extensions: from_path is case sensitive
    ("UP.RS", "fn up() {}\n"),
    ("UP.PY", "def up():\n    pass\n"),
    ("Mixed.Ts", "export function m() {}\n"),
    // rejected by should_index
    ("notes.txt", "hello\n"),
    ("README.md", "# readme\n"),
    ("data.json", "{}\n"),
    ("Makefile", "all:\n"),
    ("noext", "fn x() {}\n"),
    ("trailing.", "x\n"),
    ("a.rs.bak", "fn old() {}\n"),
    ("a.min.css", "a{}\n"),
    // skipped dirs: dot dirs, IGNORED_DIRS at any depth
    (".hidden/x.rs", "fn x() {}\n"),
    (".hidden/x.py", "def x():\n    pass\n"),
    ("src/.secret/y.go", "package y\n"),
    ("node_modules/m/index.js", "function m() {}\n"),
    ("web/node_modules/n.ts", "export const n = 1\n"),
    ("target/debug/t.rs", "fn t() {}\n"),
    ("build/b.c", "int bb(void) { return 0; }\n"),
    ("dist/d.js", "function dd() {}\n"),
    ("vendor/v.go", "package v\n"),
    ("coverage/c.py", "def cc():\n    pass\n"),
    // matches of the fixture ignore file (names listed below)
    ("skip_me.py", "def s():\n    pass\n"),
    ("pkg/skip_me.py", "def s():\n    pass\n"),
    ("genout/g.rs", "fn g() {}\n"),
    ("src/genout/h.kt", "fun h() {}\n"),
];

// content of the fixture ignore file, and the bare names it excludes
const IGNORE_FILE: &str = "skip_me.py\ngenout/\n";
const IGNORED_FILE_NAME: &str = "skip_me.py";
const IGNORED_DIR_NAME: &str = "genout";

// independent reference walk: root-relative paths of files should_index
// accepts, skipping dot dirs, IGNORED_DIRS and the fixture's ignored names.
fn disk_accepted(dir: &Path, rel: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if entry.path().is_dir() {
            if name.starts_with('.')
                || IGNORED_DIRS.contains(&name.as_str())
                || name == IGNORED_DIR_NAME
            {
                continue;
            }
            disk_accepted(&entry.path(), &child, out);
        } else if name != IGNORED_FILE_NAME && should_index(&child) {
            out.push(child);
        }
    }
}

// per-language file counts, keyed by the core's own language detection
fn count_by_lang<'a>(paths: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for p in paths {
        let lang = Lang::from_path(p).unwrap_or_else(|| panic!("no language for {p}"));
        *counts.entry(format!("{lang:?}")).or_insert(0) += 1;
    }
    counts
}

fn build_fixture(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cortex_langguard_{}_{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    for (rel, text) in FILES {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::write(root.join(format!(".{}", "gitignore")), IGNORE_FILE).unwrap();
    root
}

// the fixture must exercise every supported language, or the guard proves
// nothing; files of the switched-off languages (java, c, c++, ruby, kotlin)
// are in the fixture too, and none of them may be accepted
#[test]
fn reference_walk_covers_every_supported_language_and_skips_the_rest() {
    let root = build_fixture("cover");
    let mut disk = Vec::new();
    disk_accepted(&root, "", &mut disk);
    let counts = count_by_lang(disk.iter().map(String::as_str));
    for lang in ["Rust", "Python", "TypeScript", "Tsx", "Go", "JavaScript"] {
        assert!(
            counts.get(lang).copied().unwrap_or(0) >= 2,
            "fixture lacks files for {lang}: {counts:?}"
        );
    }
    for lang in ["Java", "C", "Cpp", "Ruby", "Kotlin"] {
        assert!(
            !counts.contains_key(lang),
            "{lang} must not be indexed: {counts:?}"
        );
    }
    assert!(FILES.iter().any(|(p, _)| p.ends_with(".java")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn loaded_language_counts_equal_disk_counts() {
    let root = build_fixture("loaded");
    let root_str = root.to_str().unwrap();
    let mut disk = Vec::new();
    disk_accepted(&root, "", &mut disk);
    let expected = count_by_lang(disk.iter().map(String::as_str));

    let mut agent = Agent::new();
    let n = agent.load_project(root_str);
    let loaded: Vec<String> = agent
        .overview()
        .files
        .iter()
        .map(|f| {
            f.path
                .strip_prefix(root_str)
                .unwrap_or(&f.path)
                .trim_start_matches('/')
                .to_string()
        })
        .collect();
    let actual = count_by_lang(loaded.iter().map(String::as_str));

    // name the exact files that differ before comparing counts
    let want: BTreeSet<&str> = disk.iter().map(String::as_str).collect();
    let got: BTreeSet<&str> = loaded.iter().map(String::as_str).collect();
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "accepted but not loaded: {missing:?}; loaded but not accepted: {extra:?}"
    );
    assert_eq!(loaded.len(), got.len(), "duplicate files in overview");
    assert_eq!(n, disk.len(), "load_project return value");
    assert_eq!(actual, expected, "per-language counts");
    let _ = fs::remove_dir_all(&root);
}
