//! Whole-program loading helpers. The engine is a VFS: it never touches the
//! filesystem itself (callers hand it path+text). This module holds only the
//! pure policy - which paths are worth indexing - so the filesystem walk can
//! live in an outer layer while the rule stays here, testable and shared.

use crate::lang::Lang;

/// Directory names never worth indexing: build output, dependencies, version
/// control, and tool caches. A path with any of these as a segment is skipped.
pub const IGNORED_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    "dist",
    "build",
    "out",
    "__pycache__",
    ".venv",
    "venv",
    ".mypy_cache",
    "vendor",
    ".idea",
    // agent worktrees live under .claude and must not be indexed
    ".claude",
    ".vscode",
    // tool cache and build output dirs that hold generated files
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    ".next",
    ".turbo",
    ".gradle",
    "coverage",
    ".cache",
];

/// Whether a path is a source file the engine can index: it has a supported
/// language extension (see `Lang::is_supported`) and sits in no ignored
/// directory. Path separators are
/// normalized to `/` so the rule holds on either platform.
pub fn should_index(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    if norm.split('/').any(|seg| IGNORED_DIRS.contains(&seg)) {
        return false;
    }
    Lang::from_path(&norm).is_some_and(|l| l.is_supported())
}
