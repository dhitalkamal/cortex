// shared helpers for cortex-agent integration tests: a generator for a synthetic
// rust project of N files with deterministic cross-file imports and calls.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

// distinct counter so parallel tests in one process never share a directory.
static COUNTER: AtomicUsize = AtomicUsize::new(0);

// a generated project on disk, removed when dropped.
pub struct TempProject {
    pub root: PathBuf,
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

// writes src/m0.rs .. src/m{files-1}.rs. every file defines pub fns f0..f3 and
// imports f0 from up to three other modules (k+1, k+3, k+7 mod files, skipping
// self), then calls each imported fn from its own fns. deterministic.
pub fn generate_project(files: usize, tag: &str) -> TempProject {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root =
        std::env::temp_dir().join(format!("cortex_gen_{}_{}_{}", std::process::id(), tag, id));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();

    for k in 0..files {
        let mut text = String::new();
        // pick import targets, deduplicated and never the file itself.
        let mut targets: Vec<usize> = Vec::new();
        for step in [1usize, 3, 7] {
            let j = (k + step) % files;
            if j != k && !targets.contains(&j) {
                targets.push(j);
            }
        }
        for j in &targets {
            text.push_str(&format!("use crate::m{j}::f0 as f0_m{j};\n"));
        }
        text.push('\n');
        for i in 0..4 {
            text.push_str(&format!(
                "pub fn f{i}(x: i32) -> i32 {{\n    let mut acc = x + {i};\n"
            ));
            for j in &targets {
                text.push_str(&format!("    acc += f0_m{j}(acc);\n"));
            }
            text.push_str("    acc\n}\n\n");
        }
        fs::write(root.join("src").join(format!("m{k}.rs")), text).unwrap();
    }
    TempProject { root }
}

// like generate_project, but appends to every file one private top-level fn that
// nothing calls (unused def), one unused import, and one call to a name that is
// defined nowhere (unresolved reference). names carry the file index.
pub fn generate_project_with_problems(files: usize, tag: &str) -> TempProject {
    let project = generate_project(files, tag);
    for k in 0..files {
        let path = project.root.join("src").join(format!("m{k}.rs"));
        // import f1 from another generated module (k+2 mod files; needs files >= 2,
        // std paths do not resolve in the engine) and never use it.
        let next = (k + 2) % files;
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str(&format!(
            "use crate::m{next}::f1 as Unused{k};\n\nfn orphan{k}(x: i32) -> i32 {{\n    x\n}}\n\npub fn broken{k}(x: i32) -> i32 {{\n    missing{k}(x)\n}}\n"
        ));
        fs::write(&path, text).unwrap();
    }
    project
}

// loads a problem-laden generated project through Agent::load_project.
pub fn load_generated_with_problems(files: usize, tag: &str) -> (Agent, TempProject) {
    let project = generate_project_with_problems(files, tag);
    let mut agent = Agent::new();
    let loaded = agent.load_project(project.root.to_str().unwrap());
    assert_eq!(loaded, files, "every generated file should be indexed");
    (agent, project)
}

// generates the project and loads it through Agent::load_project (which always
// loads the whole program; there is no separate whole_program switch).
pub fn load_generated(files: usize, tag: &str) -> (Agent, TempProject) {
    let project = generate_project(files, tag);
    let mut agent = Agent::new();
    let loaded = agent.load_project(project.root.to_str().unwrap());
    assert_eq!(loaded, files, "every generated file should be indexed");
    (agent, project)
}
