// a throwaway project on disk for entry point tests: manifests are read from
// disk, so every case writes real files into its own temp dir (tests run in
// parallel), removed on drop. rows are relative to the project root.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::{Agent, EntryPoint};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// (relative path, 1-based line, kind, name)
pub type Row = (String, usize, &'static str, String);

pub fn row(path: &str, line: usize, kind: &'static str, name: &str) -> Row {
    (path.to_string(), line, kind, name.to_string())
}

pub struct EpProj {
    root: PathBuf,
    agent: Agent,
}

impl Drop for EpProj {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl EpProj {
    pub fn new(files: &[(&str, &str)]) -> EpProj {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("cortex_entry_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (rel, text) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let mut agent = Agent::new();
        agent.load_project(root.to_str().unwrap());
        EpProj { root, agent }
    }

    pub fn raw(&self, root: Option<&str>) -> Vec<EntryPoint> {
        self.agent.entry_points(root)
    }

    /// entries under `sub` (relative to the project root; the whole project
    /// when None), with root-relative paths. every reason must be non-empty.
    pub fn rows_under(&self, sub: Option<&str>) -> Vec<Row> {
        let abs = sub.map(|s| self.root.join(s).to_str().unwrap().to_string());
        let prefix = self.root.to_str().unwrap().len() + 1;
        self.raw(abs.as_deref())
            .into_iter()
            .map(|e| {
                assert!(!e.reason.trim().is_empty(), "empty reason for {}", e.name);
                (
                    e.path[prefix.min(e.path.len())..].to_string(),
                    e.line,
                    e.kind,
                    e.name,
                )
            })
            .collect()
    }

    pub fn rows(&self) -> Vec<Row> {
        self.rows_under(None)
    }

    /// the reason text of the entry with this name and kind.
    pub fn reason_of(&self, kind: &str, name: &str) -> String {
        self.raw(None)
            .into_iter()
            .find(|e| e.kind == kind && e.name == name)
            .unwrap_or_else(|| panic!("no {kind} entry named {name}"))
            .reason
    }
}
