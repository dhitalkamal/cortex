// a throwaway project on disk for dead code tests: real files in their own
// temp dir (tests run in parallel), removed on drop. findings are reported
// with root-relative paths, evidence included.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::{Agent, DeadFinding};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// (path, line, kind, name, confidence, evidence), all root-relative.
pub type Row = (String, usize, &'static str, String, &'static str, String);

pub fn dead(
    path: &str,
    line: usize,
    kind: &'static str,
    name: &str,
    confidence: &'static str,
    evidence: &str,
) -> Row {
    (
        path.to_string(),
        line,
        kind,
        name.to_string(),
        confidence,
        evidence.to_string(),
    )
}

pub struct DeadProj {
    pub root: PathBuf,
    pub agent: Agent,
}

impl Drop for DeadProj {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl DeadProj {
    pub fn new(files: &[(&str, &str)]) -> DeadProj {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("cortex_dead_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (rel, text) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let mut agent = Agent::new();
        agent.load_project(root.to_str().unwrap());
        DeadProj { root, agent }
    }

    pub fn raw(&self, sub: Option<&str>) -> Vec<DeadFinding> {
        let abs = sub.map(|s| self.root.join(s).to_str().unwrap().to_string());
        self.agent.dead_code(abs.as_deref())
    }

    pub fn rows_under(&self, sub: Option<&str>) -> Vec<Row> {
        let prefix = format!("{}/", self.root.to_str().unwrap());
        self.raw(sub)
            .into_iter()
            .map(|f| {
                (
                    f.path.replace(&prefix, ""),
                    f.line,
                    f.kind,
                    f.name,
                    f.confidence,
                    f.evidence.replace(&prefix, ""),
                )
            })
            .collect()
    }

    pub fn rows(&self) -> Vec<Row> {
        self.rows_under(None)
    }
}
