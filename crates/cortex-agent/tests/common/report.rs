// helpers for map report tests: a throwaway project in its own temp dir
// (tests run in parallel), report section slicing, and the shared fixture.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub const HEADINGS: [&str; 7] = [
    "# Map report",
    "## Summary",
    "## Entry points",
    "## Problems",
    "## Dead code",
    "## Hot spots",
    "## Cycles",
];

pub struct RepProj {
    pub root: PathBuf,
    pub agent: Agent,
}

impl Drop for RepProj {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl RepProj {
    pub fn new(files: &[(String, String)]) -> RepProj {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("cortex_rep_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (rel, text) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let mut agent = Agent::new();
        agent.load_project(root.to_str().unwrap());
        RepProj { root, agent }
    }

    pub fn root_str(&self) -> &str {
        self.root.to_str().unwrap()
    }

    pub fn report(&self) -> String {
        self.agent.map_report(self.root_str())
    }
}

pub fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

// a rust bin (entry point), a ts import cycle, a ts hub imported by two files
// (hot spot) and an unreferenced ts file (dead file).
pub fn mixed_fixture() -> Vec<(String, String)> {
    owned(&[
        ("Cargo.toml", "[package]\nname = \"pk\"\n"),
        ("src/main.rs", "fn main() {}\n"),
        (
            "a.ts",
            "import { b } from \"./b\";\nexport const a = () => b();\n",
        ),
        (
            "b.ts",
            "import { a } from \"./a\";\nexport const b = () => a();\n",
        ),
        ("hub.ts", "export const v = 1;\n"),
        (
            "h1.ts",
            "import { v } from \"./hub\";\nexport const h1 = v;\n",
        ),
        (
            "h2.ts",
            "import { v } from \"./hub\";\nexport const h2 = v;\n",
        ),
        ("lonely.ts", "export const lonely = 1;\n"),
    ])
}

/// the lines of a section (heading excluded) up to the next `## ` heading,
/// blank lines dropped. panics when the heading is missing.
pub fn section<'a>(report: &'a str, heading: &str) -> Vec<&'a str> {
    let mut lines = report.lines().skip_while(|l| *l != heading);
    assert!(
        lines.next().is_some(),
        "missing heading {heading}:\n{report}"
    );
    lines
        .take_while(|l| !l.starts_with("## "))
        .filter(|l| !l.trim().is_empty())
        .collect()
}

/// the count on a Summary line such as `files: 12` or `- files: 12`.
pub fn summary_count(report: &str, label: &str) -> usize {
    let want = format!("{label}: ");
    for line in section(report, "## Summary") {
        let line = line.trim().trim_start_matches("- ");
        if let Some(n) = line.strip_prefix(&want) {
            return n
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("bad count: {line}"));
        }
    }
    panic!("no summary line for {label}:\n{report}");
}
