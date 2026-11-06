// a throwaway project on disk for goto tests: each one gets its own
// directory (tests run in parallel), removed on drop.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cortex_agent::Agent;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct Proj {
    root: PathBuf,
    agent: Agent,
}

impl Drop for Proj {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Proj {
    pub fn new(files: &[(&str, &str)]) -> Proj {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("cortex_goto_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (rel, text) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let mut agent = Agent::new();
        agent.load_project(root.to_str().unwrap());
        Proj { root, agent }
    }

    /// goto at the `|` in `at`, which must occur once in `rel` once the
    /// marker is removed. Gives (relative path, line) pairs.
    pub fn goto(&self, rel: &str, at: &str) -> Vec<(String, usize)> {
        let path = self.root.join(rel);
        let src = fs::read_to_string(&path).unwrap();
        let cursor = at.find('|').expect("marker");
        let plain = at.replacen('|', "", 1);
        let start = src.find(&plain).expect("context not found");
        assert_eq!(src.matches(&plain).count(), 1, "context not unique");
        let id = self.agent.id_of(path.to_str().unwrap()).unwrap();
        let prefix = self.root.to_str().unwrap().len() + 1;
        self.agent
            .goto_definition(id, start + cursor)
            .into_iter()
            .map(|l| (l.path[prefix.min(l.path.len())..].to_string(), l.line))
            .collect()
    }
}
