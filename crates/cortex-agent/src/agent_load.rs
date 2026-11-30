//! Reading files into the engine: hand-opened files and whole projects. This
//! is where the agent does disk reads (the engine is a VFS), so it is also
//! where each file's on-disk baseline for `save` is recorded.

use cortex_core::FileId;

use crate::agent::Agent;

impl Agent {
    pub fn open(&mut self, path: &str, text: &str) -> FileId {
        let id = self.engine.open(path, text);
        // the disk version, not `text`: text that differs from disk is an
        // unsaved edit
        if let Ok(disk) = std::fs::read_to_string(path) {
            self.set_baseline(id, &disk);
        }
        id
    }

    /// Load an entire project rooted at `root`: walk the filesystem for indexable
    /// source files, read them, and hand them to the engine as one program.
    /// Returns how many files were newly indexed. This is where the agent side
    /// does filesystem I/O; the engine itself stays a VFS. After this, queries
    /// like find-usages and the dependency graph see the whole program.
    pub fn load_project(&mut self, root: &str) -> usize {
        let root_dir = root.trim_end_matches('/').to_string();
        if !self.roots.contains(&root_dir) {
            self.roots.push(root_dir);
        }
        let mut files = Vec::new();
        crate::walk::collect_sources(std::path::Path::new(root), &mut files);
        // fingerprint the texts as read, before load_files takes them
        let read: Vec<(String, u64)> = files
            .iter()
            .map(|(path, text)| (path.clone(), crate::agent_save::fingerprint(text)))
            .collect();
        let n = self.engine.load_files(files);
        // a file already loaded keeps its baseline: load_files skipped it too
        for (path, print) in read {
            if let Some(id) = self.engine.id_of(&path) {
                self.baselines.entry(id).or_insert(print);
            }
        }
        n
    }
}
