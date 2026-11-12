//! Package-declared globals for javascript and typescript. `describe`, `it`,
//! `before` and friends are ambient only when a package.json lists the runner
//! and only in that package's test files; `React` is the UMD global of
//! `@types/react`. They resolve per package instead of through a blanket
//! allowlist.

use crate::module::raw_path_key;

/// A runner whose package is named in a package.json.
#[derive(Clone, Copy, PartialEq)]
enum Runner {
    Mocha,
    Jest,
    Vitest,
    Jasmine,
    React,
}

impl Runner {
    fn from_package(name: &str) -> Option<Runner> {
        match name {
            "mocha" | "@types/mocha" => Some(Runner::Mocha),
            "jest" | "@types/jest" | "ts-jest" => Some(Runner::Jest),
            "vitest" => Some(Runner::Vitest),
            "jasmine" | "jasmine-core" | "@types/jasmine" => Some(Runner::Jasmine),
            "react" | "@types/react" => Some(Runner::React),
            _ => None,
        }
    }

    // only test runners are limited to test files
    fn test_only(self) -> bool {
        self != Runner::React
    }

    // the globals the runner installs (mocha bdd and tdd, jest, vitest, jasmine)
    fn globals(self) -> &'static [&'static str] {
        match self {
            Runner::Mocha => &[
                "describe",
                "context",
                "it",
                "specify",
                "before",
                "after",
                "beforeEach",
                "afterEach",
                "xdescribe",
                "xcontext",
                "xit",
                "xspecify",
                "run",
                "suite",
                "test",
                "setup",
                "teardown",
                "suiteSetup",
                "suiteTeardown",
            ],
            Runner::Jest => &[
                "describe",
                "it",
                "test",
                "expect",
                "beforeAll",
                "beforeEach",
                "afterAll",
                "afterEach",
                "xdescribe",
                "xit",
                "xtest",
                "fdescribe",
                "fit",
                "jest",
            ],
            Runner::Vitest => &[
                "describe",
                "it",
                "test",
                "expect",
                "vi",
                "beforeAll",
                "beforeEach",
                "afterAll",
                "afterEach",
                "suite",
                "bench",
                "expectTypeOf",
                "assertType",
                "assert",
                "chai",
                "onTestFinished",
                "onTestFailed",
            ],
            Runner::React => &["React"],
            Runner::Jasmine => &[
                "describe",
                "it",
                "expect",
                "beforeAll",
                "beforeEach",
                "afterAll",
                "afterEach",
                "xdescribe",
                "xit",
                "fdescribe",
                "fit",
                "spyOn",
                "pending",
                "fail",
                "jasmine",
            ],
        }
    }
}

/// The runners declared by every package.json of the program.
#[derive(Default, Clone)]
pub struct TestEnvs {
    // (package dir as a raw path key, runners listed there)
    packages: Vec<(String, Vec<Runner>)>,
    // (dir holding a vitest/jest config file, its runner)
    configs: Vec<(String, Runner)>,
}

impl TestEnvs {
    /// Register one package.json. `dir` is the directory holding it.
    pub fn add_package_json(&mut self, dir: &str, text: &str) {
        let runners: Vec<Runner> = json_keys(text)
            .iter()
            .filter_map(|k| Runner::from_package(k))
            .collect();
        self.packages.push((raw_path_key(dir), runners));
    }

    /// Register a runner config file (`vitest.config.ts`, `jest.config.js`)
    /// found in `dir`: its runner applies to the test files below it.
    pub fn add_runner_config(&mut self, dir: &str, file_name: &str) {
        let runner = if file_name.starts_with("vitest.") {
            Runner::Vitest
        } else if file_name.starts_with("jest.") {
            Runner::Jest
        } else {
            return;
        };
        self.configs.push((raw_path_key(dir), runner));
    }

    /// Whether `name` is a package global for the file at `path`: its nearest
    /// package.json must list a package that installs `name`, and a test
    /// runner's names apply only in test files. In a test file a runner named
    /// by any ancestor package.json or config file counts too, so a workspace
    /// package inherits the runner of the repo root.
    pub fn is_test_global(&self, path: &str, name: &str) -> bool {
        let in_test = is_test_path(path);
        let key = raw_path_key(path);
        let above =
            |dir: &str| dir.is_empty() || key.strip_prefix(dir).is_some_and(|r| r.starts_with('/'));
        let nearest = self
            .packages
            .iter()
            .filter(|(dir, _)| above(dir))
            .max_by_key(|(dir, _)| dir.len());
        let own = nearest.is_some_and(|(_, runners)| {
            runners
                .iter()
                .any(|r| (in_test || !r.test_only()) && r.globals().contains(&name))
        });
        if own || !in_test {
            return own;
        }
        let from_package = self
            .packages
            .iter()
            .filter(|(dir, _)| above(dir))
            .flat_map(|(_, runners)| runners)
            .any(|r| r.test_only() && r.globals().contains(&name));
        from_package
            || self
                .configs
                .iter()
                .any(|(dir, r)| above(dir) && r.globals().contains(&name))
    }
}

/// A file in a test directory or named like a test (`a.test.ts`, `a_test.js`).
fn is_test_path(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    let mut segs: Vec<&str> = norm.split('/').collect();
    let file = segs.pop().unwrap_or("");
    let stem = file.split('.').next().unwrap_or(file);
    segs.iter().any(|s| {
        matches!(
            *s,
            "test" | "tests" | "__tests__" | "spec" | "specs" | "__mocks__"
        )
    }) || file.contains(".test.")
        || file.contains(".spec.")
        || stem.ends_with("_test")
        || stem.ends_with("-test")
}

/// Every object key in a json text (a string followed by a colon), which is
/// where dependency names live. Values and arrays are skipped so a package
/// merely mentioned in a script or name does not count.
fn json_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        let mut escaped = false;
        for (_, c) in chars.by_ref() {
            if escaped {
                s.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                break;
            } else {
                s.push(c);
            }
        }
        while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {}
        if chars.peek().is_some_and(|(_, c)| *c == ':') {
            keys.push(s);
        }
    }
    keys
}
