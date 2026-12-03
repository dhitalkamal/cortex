//! What dead code detection needs to know about files besides the graph:
//! entry points, tests, config files, and which defs are a public API.

use std::collections::{BTreeSet, HashSet};

use crate::agent::Agent;
use crate::dead_code_reexports::star_reexported;
use crate::entry_points::EntryPoint;
use crate::entry_points_manifest::Manifests;
use crate::entry_points_scan::{dir_of, file_name};
use crate::entry_points_scripts::is_script_ref;

/// Language family of a path, by extension.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tongue {
    Rust,
    Python,
    Script,
    Go,
}

pub(crate) fn tongue_of(path: &str) -> Option<Tongue> {
    let name = file_name(path);
    if name.ends_with(".d.ts") {
        return None;
    }
    match name.rsplit_once('.')?.1 {
        "rs" => Some(Tongue::Rust),
        "py" => Some(Tongue::Python),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => Some(Tongue::Script),
        "go" => Some(Tongue::Go),
        _ => None,
    }
}

pub(crate) struct Facts {
    pub(crate) entries: Vec<EntryPoint>,
    entry_files: HashSet<String>,
    // files whose exported defs are live because a framework or a package
    // manifest points at the file as a whole
    api_files: HashSet<String>,
    // files a package script or ci workflow runs by path
    script_ref_files: HashSet<String>,
    // script files an api file forwards with `export *`: all their exports
    // are public
    star_files: BTreeSet<String>,
    test_files: HashSet<String>,
    go_main_files: HashSet<String>,
    manifests: Manifests,
    lib_dirs: BTreeSet<String>,
    // package dirs with no loaded entry file: their exports are unknown, so
    // every export counts as public
    open_pkg_dirs: BTreeSet<String>,
}

impl Facts {
    /// `entries` is `agent.entry_points(None)`, passed in so a caller that
    /// already has it does not scan the project again.
    pub(crate) fn new(agent: &Agent, entries: Vec<EntryPoint>) -> Facts {
        let manifests = Manifests::read(&agent.roots);
        let loaded: Vec<(String, String)> = agent
            .engine
            .open_files()
            .into_iter()
            .filter_map(|f| Some((agent.engine.path_of(f)?, agent.engine.text(f))))
            .collect();
        let paths: HashSet<&str> = loaded.iter().map(|(p, _)| p.as_str()).collect();
        let entry_files = entries.iter().map(|e| e.path.clone()).collect();
        let api_files: HashSet<String> = entries
            .iter()
            .filter(|e| {
                e.line == 1
                    && (matches!(e.kind, "export" | "route" | "framework") || is_script_ref(e))
            })
            .map(|e| e.path.clone())
            .collect();
        let script_ref_files = entries
            .iter()
            .filter(|e| is_script_ref(e))
            .map(|e| e.path.clone())
            .collect();
        let star_files = star_reexported(&api_files, &loaded);
        let mut test_files: HashSet<String> = entries
            .iter()
            // a rust or python `#[test]` fn says nothing about its whole
            // file; only script test files are named as a whole
            .filter(|e| e.kind == "test" && tongue_of(&e.path) == Some(Tongue::Script))
            .map(|e| e.path.clone())
            .collect();
        for (p, _) in &loaded {
            if looks_like_test(rel_of(&agent.roots, p)) {
                test_files.insert(p.clone());
            }
        }
        let go_main_files = loaded
            .iter()
            .filter(|(p, t)| tongue_of(p) == Some(Tongue::Go) && is_go_main(t))
            .map(|(p, _)| p.clone())
            .collect();
        let lib_dirs = manifests
            .cargo
            .iter()
            .filter(|(d, _)| paths.contains(format!("{d}/src/lib.rs").as_str()))
            .map(|(d, _)| d.clone())
            .collect();
        let open_pkg_dirs = manifests
            .package
            .iter()
            .map(|(d, _)| d.clone())
            .filter(|d| !api_files.iter().any(|f| under(f, d)))
            .collect();
        Facts {
            entries,
            entry_files,
            api_files,
            script_ref_files,
            star_files,
            test_files,
            go_main_files,
            manifests,
            lib_dirs,
            open_pkg_dirs,
        }
    }

    pub(crate) fn is_entry_file(&self, path: &str) -> bool {
        self.entry_files.contains(path)
    }

    /// Whether an api file forwards this file wholesale.
    pub(crate) fn is_star_reexported(&self, path: &str) -> bool {
        self.star_files.contains(path)
    }

    pub(crate) fn is_test(&self, path: &str) -> bool {
        self.test_files.contains(path)
    }

    /// Files an outside reader is expected to import from: crate roots,
    /// package exports, python package inits. What they import is public.
    pub(crate) fn is_api_file(&self, path: &str) -> bool {
        self.api_files.contains(path)
            || file_name(path) == "__init__.py"
            || (tongue_of(path) == Some(Tongue::Rust) && self.in_lib_crate(path))
    }

    /// Whether a def visible outside its file is part of the project's
    /// public API, so no caller inside the project is needed.
    pub(crate) fn is_public_api(&self, path: &str, exported: bool) -> bool {
        if !exported {
            return false;
        }
        match tongue_of(path) {
            Some(Tongue::Rust) => self.in_lib_crate(path),
            Some(Tongue::Python) => {
                file_name(path) == "__init__.py" || self.script_ref_files.contains(path)
            }
            Some(Tongue::Script) => {
                self.api_files.contains(path)
                    || self.star_files.contains(path)
                    || self.in_open_package(path)
            }
            Some(Tongue::Go) => !self.go_main_files.contains(path),
            None => false,
        }
    }

    /// Files that are never dead because something other than an import
    /// loads them: tooling config, crate roots, package markers.
    pub(crate) fn is_config_or_root(&self, path: &str) -> bool {
        let name = file_name(path);
        const NAMES: [&str; 10] = [
            "setup.py",
            "conftest.py",
            "__main__.py",
            "__init__.py",
            "wsgi.py",
            "asgi.py",
            "noxfile.py",
            "build.rs",
            "lib.rs",
            "main.rs",
        ];
        if NAMES.contains(&name) || name.starts_with('.') || is_sphinx_conf(path) {
            return true;
        }
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        if stem.ends_with(".config") || stem.contains(".setup") || stem.starts_with("setup") {
            return true;
        }
        self.manifests.is_cargo_bin(path)
            || (tongue_of(path) == Some(Tongue::Rust)
                && path
                    .split('/')
                    .any(|p| matches!(p, "bin" | "benches" | "examples")))
    }

    /// Defs a runtime or tool calls by name with no import in the project:
    /// python module hooks (PEP 562) and everything in a sphinx `conf.py`.
    pub(crate) fn is_runtime_called(&self, path: &str, name: &str) -> bool {
        is_sphinx_conf(path)
            || (tongue_of(path) == Some(Tongue::Python)
                && matches!(name, "__getattr__" | "__dir__"))
    }

    fn in_lib_crate(&self, path: &str) -> bool {
        if self.manifests.is_cargo_bin(path) {
            return false;
        }
        nearest_dir(self.manifests.cargo.iter().map(|(d, _)| d.as_str()), path)
            .is_some_and(|d| self.lib_dirs.contains(d))
    }

    fn in_open_package(&self, path: &str) -> bool {
        nearest_dir(self.manifests.package.iter().map(|(d, _)| d.as_str()), path)
            .is_some_and(|d| self.open_pkg_dirs.contains(d))
    }
}

// sphinx runs docs/conf.py itself; a conf.py elsewhere is just a module
fn is_sphinx_conf(path: &str) -> bool {
    file_name(path) == "conf.py"
        && dir_of(path)
            .split('/')
            .next_back()
            .is_some_and(|d| matches!(d, "docs" | "doc"))
}

fn under(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
}

fn nearest_dir<'a>(dirs: impl Iterator<Item = &'a str>, path: &str) -> Option<&'a str> {
    dirs.filter(|d| under(path, d)).max_by_key(|d| d.len())
}

fn rel_of<'a>(roots: &[String], path: &'a str) -> &'a str {
    roots
        .iter()
        .find_map(|r| path.strip_prefix(r.as_str())?.strip_prefix('/'))
        .unwrap_or(path)
}

fn is_go_main(text: &str) -> bool {
    text.lines()
        .find_map(|l| l.strip_prefix("package "))
        .is_some_and(|p| p.split_whitespace().next() == Some("main"))
}

// test files by naming convention, beside the ones entry detection found
fn looks_like_test(rel: &str) -> bool {
    let name = file_name(rel);
    dir_of(rel)
        .split('/')
        .any(|p| matches!(p, "tests" | "test" | "__tests__"))
        || name.starts_with("test_")
        || name.contains("_test.")
        || name.contains(".test.")
        || name.contains(".spec.")
}
