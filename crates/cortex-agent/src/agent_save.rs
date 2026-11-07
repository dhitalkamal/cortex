//! Writing cortex's in-memory edits back to disk, one file at a time. The
//! engine is a VFS: rename, extract, inline and quick fixes change only its
//! copy. `save` is the one place that writes a file, and it refuses whenever
//! the write could lose work or would change nothing.
//!
//! Each file read from disk (load_project, or open_file on a path that
//! exists) keeps a fingerprint of the text as read. Before writing, the disk
//! must still match it: otherwise someone else edited the file since, and
//! overwriting would drop their change. After a save the fingerprint moves to
//! the saved text.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use cortex_core::FileId;

use crate::agent::Agent;

impl Agent {
    /// Write `file`'s in-memory text to its path on disk. Returns the path
    /// written, or why nothing was written.
    pub fn save(&mut self, file: FileId) -> Result<String, String> {
        let path = self
            .engine
            .path_of(file)
            .ok_or_else(|| "unknown file".to_string())?;
        let Some(&base) = self.baselines.get(&file) else {
            return Err(format!(
                "{path} was not read from disk, so save cannot tell what would be overwritten"
            ));
        };
        let text = self.engine.text(file);
        if fingerprint(&text) == base {
            return Err(format!("{path} has no unsaved in-memory edits"));
        }
        let disk =
            std::fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
        if fingerprint(&disk) != base {
            return Err(format!(
                "{path} changed on disk since cortex read it; open_file it again to take the disk version, then redo the edit"
            ));
        }
        std::fs::write(&path, &text).map_err(|e| format!("cannot write {path}: {e}"))?;
        self.baselines.insert(file, fingerprint(&text));
        Ok(path)
    }

    /// The path `file` was loaded or opened under.
    pub fn path_of(&self, file: FileId) -> Option<String> {
        self.engine.path_of(file)
    }

    /// Record `text` as what `file` holds on disk.
    pub(crate) fn set_baseline(&mut self, file: FileId, text: &str) {
        self.baselines.insert(file, fingerprint(text));
    }
}

/// A fingerprint of a file's text. Only compared within one process, so the
/// std hasher's per-build seed does not matter.
pub(crate) fn fingerprint(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}
