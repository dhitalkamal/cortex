//! The save tool: write one file's in-memory edits to disk. Path policy
//! lives here (inside the loaded project only); the agent checks the rest.

use serde_json::Value;

use super::Server;
use crate::compact::{normalize_abs, relativize};

impl Server {
    /// Write one file's in-memory edits to disk, only inside the loaded
    /// project: a path outside it, or no project at all, is refused before
    /// anything is written. The agent refuses the rest (no unsaved edits,
    /// changed on disk since read).
    pub(super) fn save(&mut self, args: &Value) -> Result<String, String> {
        let file = self.file(args)?;
        let root = self.root.clone().ok_or_else(|| {
            "save writes only inside a loaded project; call load_project first".to_string()
        })?;
        let path = self.agent.path_of(file).unwrap_or_default();
        let base = normalize_abs(&root).unwrap_or_else(|| root.clone());
        let inside = path
            .strip_prefix(base.trim_end_matches('/'))
            .is_some_and(|rest| rest.starts_with('/'));
        if !inside {
            return Err(format!(
                "{path} is outside the loaded project {root}; save refuses to write it"
            ));
        }
        let saved = self.agent.save(file)?;
        Ok(format!("saved {}", relativize(Some(&root), &saved)))
    }
}
